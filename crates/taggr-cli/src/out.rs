//! What the commands print: one view per object, as compact text or JSON.

use serde::Serialize;
use std::collections::BTreeMap;
use taggr_core::api::{self, Item, Notification, PostId, Predicate, Realm, SearchResult, User};

const HOUR_NS: u64 = 3_600_000_000_000;

/// Nanoseconds since the epoch as `2026-11-29 08:00 UTC`.
pub fn time(ns: u64) -> String {
    chrono::DateTime::from_timestamp((ns / 1_000_000_000) as i64, 0)
        .map(|d| d.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_default()
}

fn skip_false(b: &bool) -> bool {
    !*b
}

fn skip_zero(n: &usize) -> bool {
    *n == 0
}

#[derive(Serialize)]
pub struct PollView {
    pub options: Vec<String>,
    pub votes: Vec<usize>,
    pub closes: String,
}

#[derive(Serialize)]
pub struct PostView {
    pub id: PostId,
    pub author: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub realm: Option<String>,
    pub time: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<PostId>,
    #[serde(skip_serializing_if = "skip_zero")]
    pub replies: usize,
    /// Reaction id → number of users.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub reactions: BTreeMap<u16, usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll: Option<PollView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repost_of: Option<PostId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal: Option<u32>,
    #[serde(skip_serializing_if = "skip_false")]
    pub edited: bool,
    #[serde(skip_serializing_if = "skip_false")]
    pub deleted: bool,
    #[serde(skip_serializing_if = "skip_false")]
    pub encrypted: bool,
    pub body: String,
}

impl PostView {
    /// `local`: a local replica's `host:port`, for picture URLs.
    pub fn new(it: &Item, local: Option<&str>) -> PostView {
        let p = &it.post;
        let mut body = p.body.clone();
        for (key, url) in p.images(local) {
            body = body.replace(&format!("(/blob/{key})"), &format!("({url})"));
        }
        let poll = p.poll().map(|poll| PollView {
            options: poll.options.clone(),
            votes: (0..poll.options.len() as u16)
                .map(|i| poll.votes.get(&i).map(|v| v.len()).unwrap_or(0))
                .collect(),
            closes: time(p.timestamp + poll.deadline * HOUR_NS),
        });
        let (repost_of, proposal) = match &p.extension {
            Some(api::Extension::Repost(r)) => (Some(*r), None),
            Some(api::Extension::Proposal(n)) => (None, Some(*n)),
            _ => (None, None),
        };
        PostView {
            id: p.id,
            author: it.meta.author_name.clone(),
            realm: p.realm.clone(),
            time: time(p.timestamp),
            parent: p.parent,
            replies: p.children.len(),
            reactions: p
                .reactions
                .iter()
                .filter(|(_, u)| !u.is_empty())
                .map(|(r, u)| (*r, u.len()))
                .collect(),
            poll,
            repost_of,
            proposal,
            edited: !p.patches.is_empty(),
            deleted: p.deleted(),
            encrypted: p.encrypted,
            body,
        }
    }

    /// A header line, then the body indented by two spaces.
    pub fn text(&self) -> String {
        let mut h = vec![format!("[#{}] @{}", self.id, self.author)];
        if let Some(r) = &self.realm {
            h.push(format!("/{r}"));
        }
        h.push(self.time.clone());
        if let Some(p) = self.parent {
            h.push(format!("re #{p}"));
        }
        if let Some(r) = self.repost_of {
            h.push(format!("repost of #{r}"));
        }
        if let Some(n) = self.proposal {
            h.push(format!("proposal {n}"));
        }
        match self.replies {
            0 => {}
            1 => h.push("1 reply".into()),
            n => h.push(format!("{n} replies")),
        }
        if !self.reactions.is_empty() {
            h.push(
                self.reactions
                    .iter()
                    .map(|(r, n)| format!("{}{n}", api::reaction_icon(*r)))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        for (on, label) in [
            (self.edited, "edited"),
            (self.deleted, "deleted"),
            (self.encrypted, "encrypted"),
        ] {
            if on {
                h.push(label.into());
            }
        }
        let mut s = h.join(" · ");
        s.push('\n');
        s.push_str(&indent(&self.body));
        if let Some(poll) = &self.poll {
            s.push_str(&format!("\n  poll, closes {}:", poll.closes));
            for (i, (o, v)) in poll.options.iter().zip(&poll.votes).enumerate() {
                s.push_str(&format!("\n  {}. {o} ({v} votes)", i + 1));
            }
        }
        s
    }
}

fn indent(body: &str) -> String {
    body.trim_end()
        .lines()
        .map(|l| {
            if l.is_empty() {
                String::new()
            } else {
                format!("  {l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Serialize)]
pub struct NoteView {
    pub id: u64,
    pub read: bool,
    pub text: String,
    /// Posts the notification is about.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub posts: Vec<PostId>,
}

impl NoteView {
    pub fn new(id: u64, n: &Notification, read: bool) -> NoteView {
        let posts = match n {
            Notification::NewPost(_, p) => vec![*p],
            Notification::WatchedPostEntries(p, ids) => {
                std::iter::once(*p).chain(ids.iter().copied()).collect()
            }
            Notification::Conditional(_, Predicate::ReportOpen(p) | Predicate::Proposal(p)) => {
                vec![*p]
            }
            _ => vec![],
        };
        NoteView {
            id,
            read,
            text: n.text(),
            posts,
        }
    }

    pub fn text(&self) -> String {
        let mut s = format!("[n{}]", self.id);
        if !self.read {
            s.push_str(" unread");
        }
        s.push_str(&format!(" · {}", self.text.replace('\n', " ")));
        if !self.posts.is_empty() {
            let ids: Vec<String> = self.posts.iter().map(|p| format!("#{p}")).collect();
            s.push_str(&format!(" · {}", ids.join(" ")));
        }
        s
    }
}

#[derive(Serialize)]
pub struct UserView {
    pub id: u64,
    pub name: String,
    pub about: String,
    pub joined: String,
    pub last_active: String,
    pub posts: u64,
    pub followers: usize,
    pub following: usize,
    pub realms: Vec<String>,
    pub principal: String,
}

impl UserView {
    pub fn new(u: &User) -> UserView {
        UserView {
            id: u.id,
            name: u.name.clone(),
            about: u.about.clone(),
            joined: time(u.timestamp),
            last_active: time(u.last_activity),
            posts: u.num_posts,
            followers: u.followers.len(),
            following: u.followees.len(),
            realms: u.realms.clone(),
            principal: u.principal.clone(),
        }
    }

    pub fn text(&self) -> String {
        let mut s = format!(
            "@{} (user {}) · joined {} · active {} · {} posts · {} followers · following {}",
            self.name,
            self.id,
            self.joined,
            self.last_active,
            self.posts,
            self.followers,
            self.following
        );
        if !self.realms.is_empty() {
            let r: Vec<String> = self.realms.iter().map(|r| format!("/{r}")).collect();
            s.push_str(&format!("\n  realms: {}", r.join(" ")));
        }
        if !self.about.trim().is_empty() {
            s.push('\n');
            s.push_str(&indent(&self.about));
        }
        s
    }
}

#[derive(Serialize)]
pub struct RealmView {
    pub name: String,
    pub members: u64,
    pub posts: u64,
    pub description: String,
}

impl RealmView {
    pub fn new(name: &str, r: &Realm) -> RealmView {
        RealmView {
            name: name.to_string(),
            members: r.num_members,
            posts: r.num_posts,
            description: r.description.clone(),
        }
    }

    pub fn text(&self) -> String {
        let first = self.description.lines().find(|l| !l.trim().is_empty());
        format!(
            "/{} · {} members · {} posts · {}",
            self.name,
            self.members,
            self.posts,
            first.unwrap_or("").trim()
        )
    }
}

#[derive(Serialize)]
pub struct HitView {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub post: Option<PostId>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub text: String,
}

impl HitView {
    pub fn new(r: &SearchResult) -> HitView {
        let kind = r.result.to_lowercase();
        HitView {
            post: (kind == "post").then_some(r.id),
            name: r.generic_id.clone(),
            text: r.relevant.replace('\n', " ").trim().to_string(),
            kind,
        }
    }

    pub fn text(&self) -> String {
        let what = match (self.kind.as_str(), self.post) {
            ("post", Some(p)) => format!("post #{p}"),
            ("user", _) => format!("user @{}", self.name),
            ("tag", _) => format!("tag #{}", self.name),
            ("realm", _) => format!("realm /{}", self.name),
            (k, _) => format!("{k} {}", self.name),
        };
        if self.text.is_empty() {
            what
        } else {
            format!("{what} · {}", self.text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use taggr_core::api::{Meta, Post};

    #[test]
    fn post_text_and_json() {
        let it = Item {
            post: Post {
                id: 7,
                parent: Some(3),
                body: "Hello\n\n![a](/blob/k1)".into(),
                realm: Some("DAO".into()),
                children: vec![9],
                reactions: [(10, vec![1, 2])].into(),
                files: [("k1@bkt".to_string(), (5, 6))].into(),
                ..Default::default()
            },
            meta: Meta {
                author_name: "alice".into(),
                ..Default::default()
            },
        };
        let v = PostView::new(&it, None);
        assert_eq!(
            v.text(),
            "[#7] @alice · /DAO · 1970-01-01 00:00 UTC · re #3 · 1 reply · ❤2\n  Hello\n\n  ![a](https://bkt.raw.icp0.io/image?offset=5&len=6)"
        );
        let j = serde_json::to_value(&v).unwrap();
        assert_eq!(j["reactions"]["10"], 2);
        assert!(j.get("poll").is_none() && j.get("deleted").is_none());
    }
}
