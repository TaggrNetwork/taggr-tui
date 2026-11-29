//! taggr-cli: Taggr for coding agents. Non-interactive commands, compact text or JSON on
//! stdout, errors on stderr, distinct exit codes. Signs in like taggr-tui: a session key
//! the user authorises in the browser.

mod config;
mod out;

use anyhow::{Result, anyhow, bail};
use config::Config;
use out::{HitView, NoteView, PostView, RealmView, UserView};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{IsTerminal, Read, Write};
use std::time::{Duration, Instant};
use taggr_core::api::{self, Api, Item, PostId, User};
use taggr_core::ic::{self, Ic};
use taggr_core::{identity, posts};

const HELP: &str = include_str!("help.txt");

/// Exit codes besides 0 (done) and 1 (any other failure).
const EXIT_USAGE: i32 = 2;
const EXIT_SIGNED_OUT: i32 = 3;

/// A wrong command line.
#[derive(Debug)]
struct Usage(String);

/// No authorised session: run `taggr-cli login`.
#[derive(Debug)]
struct SignedOut(String);

impl std::fmt::Display for Usage {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}; see taggr-cli --help", self.0)
    }
}
impl std::fmt::Display for SignedOut {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Usage {}
impl std::error::Error for SignedOut {}

fn usage(s: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Usage(s.into()))
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.is_empty() || matches!(argv[0].as_str(), "-h" | "--help" | "help") {
        print!("{HELP}");
        return;
    }
    let code = match run(argv) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("taggr-cli: {e:#}");
            if e.is::<Usage>() {
                EXIT_USAGE
            } else if e.is::<SignedOut>() {
                EXIT_SIGNED_OUT
            } else {
                1
            }
        }
    };
    std::process::exit(code);
}

#[derive(Debug, Default)]
struct Args {
    cmd: String,
    pos: Vec<String>,
    json: bool,
    dry_run: bool,
    realm: Option<String>,
    tags: Vec<String>,
    page: usize,
    body_file: Option<String>,
    anonymous: bool,
    all: bool,
    no_wait: bool,
    timeout: u64,
}

fn parse(argv: Vec<String>) -> Result<Args> {
    let mut a = Args {
        timeout: 600,
        ..Default::default()
    };
    let mut it = argv.into_iter();
    let value = |flag: &str, it: &mut std::vec::IntoIter<String>| {
        it.next()
            .ok_or_else(|| usage(format!("{flag} needs a value")))
    };
    while let Some(s) = it.next() {
        match s.as_str() {
            "--json" => a.json = true,
            "--dry-run" => a.dry_run = true,
            "--anonymous" => a.anonymous = true,
            "--all" => a.all = true,
            "--no-wait" => a.no_wait = true,
            "--realm" => a.realm = Some(value(&s, &mut it)?.trim_start_matches('/').to_string()),
            "--tag" => a
                .tags
                .push(value(&s, &mut it)?.trim_start_matches('#').to_string()),
            "--body-file" => a.body_file = Some(value(&s, &mut it)?),
            "--page" => {
                a.page = value(&s, &mut it)?
                    .parse()
                    .map_err(|_| usage("--page needs a number"))?
            }
            "--timeout" => {
                a.timeout = value(&s, &mut it)?
                    .parse()
                    .map_err(|_| usage("--timeout needs a number of seconds"))?
            }
            f if f.starts_with("--") => return Err(usage(format!("unknown option {f}"))),
            _ if a.cmd.is_empty() => a.cmd = s,
            _ => a.pos.push(s),
        }
    }
    Ok(a)
}

fn run(argv: Vec<String>) -> Result<()> {
    let a = parse(argv)?;
    let cfg = Config::load()?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(dispatch(a, cfg))
}

struct Ctx {
    api: Api,
    json: bool,
}

impl Ctx {
    /// Prints one result: `v` as a JSON line, or `text`.
    fn emit<T: Serialize>(&self, v: &T, text: impl FnOnce() -> String) -> Result<()> {
        let mut out = std::io::stdout().lock();
        if self.json {
            writeln!(out, "{}", serde_json::to_string(v)?)?;
        } else {
            writeln!(out, "{}", text())?;
        }
        out.flush()?;
        Ok(())
    }

    fn posts(&self, items: &[Item]) -> Result<()> {
        let views: Vec<PostView> = items
            .iter()
            .map(|i| PostView::new(i, self.api.local.as_deref()))
            .collect();
        self.emit(&views, || {
            if views.is_empty() {
                return "no posts".into();
            }
            views
                .iter()
                .map(PostView::text)
                .collect::<Vec<_>>()
                .join("\n\n")
        })
    }

    async fn me(&self) -> Result<User> {
        self.api.user(None).await?.ok_or_else(|| {
            anyhow::Error::new(SignedOut(
                "not signed in, or the session expired: run `taggr-cli login`".into(),
            ))
        })
    }

    async fn backend(&self) -> Result<api::Config> {
        Ok(serde_json::from_value(self.api.config_raw().await?)?)
    }
}

async fn connect(cfg: &Config, id: Option<identity::BasicIdentity>) -> Result<Api> {
    let ic = Ic::new(&cfg.url, &cfg.canister, id).await?;
    Ok(Api {
        ic,
        domain: cfg.domain.clone(),
        local: ic::local_host(&cfg.url),
    })
}

/// The stored session, if any (commands other than login never make one).
fn session() -> Option<identity::BasicIdentity> {
    identity::read_seed(&config::session_file())
        .ok()
        .map(|s| identity::identity_from_seed(&s))
}

fn arg<T: std::str::FromStr>(a: &Args, i: usize, what: &str) -> Result<T> {
    let s = a
        .pos
        .get(i)
        .ok_or_else(|| usage(format!("{} needs {what}", a.cmd)))?;
    s.trim_start_matches(['#', '@'])
        .parse()
        .map_err(|_| usage(format!("{} needs {what}, not {s}", a.cmd)))
}

/// The post body: --body-file (or `-`), else stdin when it is not a terminal.
fn body(a: &Args) -> Result<String> {
    let text = match a.body_file.as_deref() {
        Some(f) if f != "-" => {
            std::fs::read_to_string(f).map_err(|e| anyhow!("reading {f}: {e}"))?
        }
        None if std::io::stdin().is_terminal() => {
            return Err(usage("give the body on stdin or with --body-file"));
        }
        _ => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s)?;
            s
        }
    };
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err(usage("the body is empty"));
    }
    Ok(text)
}

/// Prints what a write would send instead of sending it.
fn dry(ctx: &Ctx, method: &str, args: Value, cost: Option<i64>) -> Result<()> {
    let v = json!({"dry_run": true, "method": method, "args": args, "cost": cost});
    ctx.emit(&v, || {
        let mut s = format!("dry run: would call {method} {args}");
        if let Some(c) = cost {
            s.push_str(&format!(" (costs {c} credits)"));
        }
        s
    })
}

async fn dispatch(a: Args, cfg: Config) -> Result<()> {
    match a.cmd.as_str() {
        "login" => return login(&a, &cfg).await,
        "logout" => {
            let f = config::session_file();
            if f.exists() {
                std::fs::remove_file(&f)?;
            }
            println!("signed out: the session key is deleted");
            return Ok(());
        }
        _ => {}
    }
    let ctx = Ctx {
        api: connect(&cfg, session()).await?,
        json: a.json,
    };
    let api = &ctx.api;
    let realm = a.realm.clone().unwrap_or_default();
    match a.cmd.as_str() {
        "whoami" => {
            let u = ctx.me().await?;
            let unread = u.notifications.values().filter(|(_, r)| !r).count();
            let v = json!({
                "name": u.name, "id": u.id, "credits": u.cycles, "rewards": u.rewards,
                "unread": unread, "realms": u.realms,
            });
            ctx.emit(&v, || {
                format!(
                    "@{} (user {}) · {} credits · {} reward points · {unread} unread",
                    u.name, u.id, u.cycles, u.rewards
                )
            })
        }
        "feed" => {
            let kind = a.pos.first().map(String::as_str).unwrap_or("new");
            let items = match kind {
                _ if !a.tags.is_empty() => api.posts_by_tags(&realm, &a.tags, a.page, 0).await?,
                "new" => api.last_posts(&realm, a.page, 0).await?,
                "hot" => api.hot_posts(&realm, a.page, 0).await?,
                "home" => {
                    ctx.me().await?;
                    api.personal_feed(a.page, 0).await?
                }
                k => return Err(usage(format!("unknown feed {k} (new, hot, home)"))),
            };
            ctx.posts(&items)
        }
        "post" => {
            let id: PostId = arg(&a, 0, "a post id")?;
            ctx.posts(&thread(api, id).await?)
        }
        "user" => {
            let name: String = arg(&a, 0, "a user name")?;
            let u = api
                .user(Some(&name))
                .await?
                .ok_or_else(|| anyhow!("no user {name}"))?;
            let items = api.user_feed("user_posts", &u.name, a.page, 0).await?;
            let v = UserView::new(&u);
            let views: Vec<PostView> = items
                .iter()
                .map(|i| PostView::new(i, api.local.as_deref()))
                .collect();
            ctx.emit(&json!({"user": v, "posts": views}), || {
                let mut s = v.text();
                for p in &views {
                    s.push_str("\n\n");
                    s.push_str(&p.text());
                }
                s
            })
        }
        "inbox" => {
            let u = ctx.me().await?;
            let notes: Vec<NoteView> = u
                .notifications
                .iter()
                .rev()
                .filter(|(_, (_, read))| a.all || !read)
                .map(|(id, (n, read))| NoteView::new(*id, n, *read))
                .collect();
            ctx.emit(&notes, || {
                if notes.is_empty() {
                    return "no unread notifications".into();
                }
                notes
                    .iter()
                    .map(NoteView::text)
                    .collect::<Vec<_>>()
                    .join("\n")
            })
        }
        "search" => {
            if a.pos.is_empty() {
                return Err(usage("search needs a query"));
            }
            let hits: Vec<HitView> = api
                .search(&a.pos.join(" "))
                .await?
                .iter()
                .map(HitView::new)
                .collect();
            ctx.emit(&hits, || {
                if hits.is_empty() {
                    return "nothing found".into();
                }
                hits.iter()
                    .map(HitView::text)
                    .collect::<Vec<_>>()
                    .join("\n")
            })
        }
        "realms" => {
            let list = if a.pos.is_empty() {
                api.all_realms("popularity", a.page).await?
            } else {
                api.realm_search("popularity", &a.pos.join(" ")).await?
            };
            let views: Vec<RealmView> = list.iter().map(|(n, r)| RealmView::new(n, r)).collect();
            ctx.emit(&views, || {
                views
                    .iter()
                    .map(RealmView::text)
                    .collect::<Vec<_>>()
                    .join("\n")
            })
        }
        "reactions" => {
            let c = ctx.backend().await?;
            let list: Vec<Value> = c
                .reactions
                .iter()
                .map(|(id, cost)| json!({"id": id, "icon": api::reaction_icon(*id), "cost": reaction_cost(*cost)}))
                .collect();
            ctx.emit(&list, || {
                c.reactions
                    .iter()
                    .map(|(id, cost)| {
                        let what = if *id == 1 {
                            "downvote".to_string()
                        } else {
                            format!("+{cost} reward points to the author")
                        };
                        format!(
                            "{id} {} · costs {} credits · {what}",
                            api::reaction_icon(*id),
                            reaction_cost(*cost)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
        }
        "new" | "reply" => {
            let parent: Option<PostId> = if a.cmd == "reply" {
                Some(arg(&a, 0, "the post id to reply to")?)
            } else {
                None
            };
            let text = body(&a)?;
            let realm = if parent.is_some() {
                None
            } else {
                a.realm.clone()
            };
            if a.dry_run {
                let cost = ctx.backend().await?.post_cost;
                return dry(
                    &ctx,
                    "add_post",
                    json!({"body": text, "parent": parent, "realm": realm}),
                    Some(cost),
                );
            }
            ctx.me().await?;
            let id = api.add_post(&text, vec![], parent, realm, None).await?;
            ctx.emit(&json!({"id": id}), || format!("posted #{id}"))
        }
        "edit" => {
            let id: PostId = arg(&a, 0, "a post id")?;
            let text = body(&a)?;
            let it = one(api, id).await?;
            let patch = posts::patch(&text, &it.post.body)?;
            // a top-level post keeps its realm (None would move it out)
            let realm = if it.post.parent.is_none() {
                it.post.realm.clone()
            } else {
                None
            };
            if a.dry_run {
                return dry(
                    &ctx,
                    "edit_post",
                    json!({"id": id, "body": text, "realm": realm}),
                    None,
                );
            }
            ctx.me().await?;
            api.edit_post(id, &text, vec![], patch, realm).await?;
            ctx.emit(&json!({"id": id}), || format!("edited #{id}"))
        }
        "delete" => {
            let id: PostId = arg(&a, 0, "a post id")?;
            let it = one(api, id).await?;
            let c = ctx.backend().await?;
            let costs: HashMap<u16, i64> = c.reactions.iter().copied().collect();
            let reactions: i64 = it
                .post
                .reactions
                .iter()
                .map(|(r, u)| costs.get(r).copied().unwrap_or(0).max(0) * u.len() as i64)
                .sum();
            let cost =
                reactions + c.post_cost + it.post.tree_size as i64 * c.post_deletion_penalty_factor;
            if a.dry_run {
                return dry(&ctx, "delete_post", json!({"id": id}), Some(cost));
            }
            ctx.me().await?;
            let versions = posts::versions(&it.post).map_err(|e| anyhow!(e))?;
            api.call("delete_post", vec![json!(id), json!(versions)])
                .await?;
            posts::free_files(api, &it.post.files).await;
            ctx.emit(&json!({"id": id, "cost": cost}), || {
                format!("deleted #{id} ({cost} credits)")
            })
        }
        "react" => {
            let id: PostId = arg(&a, 0, "a post id")?;
            let r: u16 = arg(&a, 1, "a reaction id (see taggr-cli reactions)")?;
            let c = ctx.backend().await?;
            let Some((_, cost)) = c.reactions.iter().find(|(x, _)| *x == r) else {
                return Err(usage(format!(
                    "unknown reaction {r} (see taggr-cli reactions)"
                )));
            };
            if a.dry_run {
                return dry(
                    &ctx,
                    "react",
                    json!({"id": id, "reaction": r}),
                    Some(reaction_cost(*cost)),
                );
            }
            ctx.me().await?;
            api.call("react", vec![json!(id), json!(r)]).await?;
            ctx.emit(&json!({"id": id, "reaction": r}), || {
                format!("reacted {} to #{id}", api::reaction_icon(r))
            })
        }
        "vote" => {
            let id: PostId = arg(&a, 0, "a poll's post id")?;
            let n: usize = arg(&a, 1, "an option number (1 is the first)")?;
            let it = one(api, id).await?;
            let Some(poll) = it.post.poll() else {
                bail!("#{id} is not a poll")
            };
            if n == 0 || n > poll.options.len() {
                return Err(usage(format!(
                    "#{id} has options 1 to {}",
                    poll.options.len()
                )));
            }
            let args = vec![json!(id), json!(n - 1), json!(a.anonymous)];
            if a.dry_run {
                return dry(&ctx, "vote_on_poll", json!(args), None);
            }
            ctx.me().await?;
            api.call("vote_on_poll", args).await?;
            ctx.emit(&json!({"id": id, "option": n}), || {
                format!("voted for option {n} on #{id}")
            })
        }
        "dismiss" => {
            let u = ctx.me().await?;
            let ids: Vec<u64> = if a.pos.iter().any(|p| p == "all") {
                u.notifications.keys().copied().collect()
            } else {
                a.pos
                    .iter()
                    .map(|p| {
                        p.trim_start_matches('n').parse().map_err(|_| {
                            usage(format!(
                                "dismiss needs notification ids (n123) or all, not {p}"
                            ))
                        })
                    })
                    .collect::<Result<_>>()?
            };
            if ids.is_empty() {
                return Err(usage("dismiss needs notification ids (n123) or all"));
            }
            if a.dry_run {
                return dry(&ctx, "clear_notifications", json!(ids), None);
            }
            api.call("clear_notifications", vec![json!(ids)]).await?;
            ctx.emit(&json!({"dismissed": ids.len()}), || {
                format!("dismissed {}", ids.len())
            })
        }
        "" => Err(usage("no command")),
        c => Err(usage(format!("unknown command {c}"))),
    }
}

/// What a reaction costs the reactor: downvotes their (negative) value, others one more.
fn reaction_cost(cost: i64) -> i64 {
    if cost < 0 { cost.abs() } else { cost + 1 }
}

async fn one(api: &Api, id: PostId) -> Result<Item> {
    api.posts(&[id])
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("no post #{id}"))
}

/// The post's ancestors, the post, then all its comments depth first.
async fn thread(api: &Api, id: PostId) -> Result<Vec<Item>> {
    let chain = api.thread(id).await?;
    let Some(root) = chain.last() else {
        bail!("no post #{id}")
    };
    let mut by: HashMap<PostId, Item> = HashMap::new();
    let mut level = root.post.children.clone();
    while !level.is_empty() && by.len() < 2000 {
        let mut next = Vec::new();
        for chunk in level.chunks(200) {
            for it in api.posts(chunk).await? {
                next.extend(it.post.children.iter().copied());
                by.insert(it.post.id, it);
            }
        }
        level = next;
    }
    let mut out = chain.clone();
    let mut stack: Vec<PostId> = root.post.children.iter().rev().copied().collect();
    while let Some(c) = stack.pop() {
        if let Some(it) = by.remove(&c) {
            stack.extend(it.post.children.iter().rev().copied());
            out.push(it);
        }
    }
    Ok(out)
}

async fn login(a: &Args, cfg: &Config) -> Result<()> {
    let id = identity::load_or_create(&config::session_file())?;
    let principal = identity::principal_of(&id);
    let ctx = Ctx {
        api: connect(cfg, Some(id)).await?,
        json: a.json,
    };
    let signed_in = |ctx: &Ctx, u: &User| {
        ctx.emit(&json!({"signed_in": true, "user": u.name}), || {
            format!("signed in as @{}", u.name)
        })
    };
    if let Some(u) = ctx.api.user(None).await? {
        return signed_in(&ctx, &u);
    }
    let listed = ctx.api.domains().await?;
    let domain = identity::delegation_domain(&cfg.domain, listed.keys());
    let local = ic::local_host(&cfg.url);
    let url = identity::delegate_url(&cfg.canister, local.as_deref(), &domain, &principal);
    ctx.emit(
        &json!({"signed_in": false, "url": url, "session": principal}),
        || {
            format!(
                "Ask the user to open this link in a browser signed in to Taggr and choose Authorise:\n{url}"
            )
        },
    )?;
    if a.no_wait {
        return Err(anyhow::Error::new(SignedOut("not authorised yet".into())));
    }
    eprintln!(
        "taggr-cli: waiting for the authorisation (up to {}s)…",
        a.timeout
    );
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(a.timeout) {
        tokio::time::sleep(Duration::from_secs(3)).await;
        if let Ok(Some(u)) = ctx.api.user(None).await {
            return signed_in(&ctx, &u);
        }
    }
    Err(anyhow::Error::new(SignedOut(format!(
        "not authorised within {}s; run `taggr-cli login` again",
        a.timeout
    ))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Args {
        parse(s.split_whitespace().map(String::from).collect()).unwrap()
    }

    #[test]
    fn parses_flags_anywhere() {
        let a = args("feed --json hot --realm /DAO --tag #rust --page 2");
        assert_eq!(a.cmd, "feed");
        assert_eq!(a.pos, vec!["hot"]);
        assert!(a.json);
        assert_eq!(a.realm.as_deref(), Some("DAO"));
        assert_eq!(a.tags, vec!["rust"]);
        assert_eq!(a.page, 2);
    }

    #[test]
    fn usage_errors() {
        let e = parse(vec!["feed".into(), "--page".into()]).unwrap_err();
        assert!(e.is::<Usage>());
        let e = parse(vec!["feed".into(), "--bogus".into()]).unwrap_err();
        assert!(e.is::<Usage>());
    }

    #[test]
    fn positional_ids_and_names() {
        let a = args("react #12 10");
        assert_eq!(arg::<u64>(&a, 0, "id").unwrap(), 12);
        assert_eq!(arg::<u16>(&a, 1, "r").unwrap(), 10);
        let a = args("user @nick");
        assert_eq!(arg::<String>(&a, 0, "name").unwrap(), "nick");
        assert!(
            arg::<u64>(&args("post x"), 0, "id")
                .unwrap_err()
                .is::<Usage>()
        );
    }
}
