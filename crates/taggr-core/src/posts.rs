//! Post helpers shared by the clients: edit patches, versions, freeing pictures.

use crate::api::{Api, Post};
use anyhow::{Result, anyhow};
use diff_match_patch_rs::{Compat, DiffMatchPatch, PatchInput};
use std::collections::BTreeMap;

/// The patch the backend stores: from the new text back to the old one.
pub fn patch(new: &str, old: &str) -> Result<String> {
    let dmp = DiffMatchPatch::new();
    let p = dmp
        .patch_make(PatchInput::<Compat>::Texts(new, old))
        .map_err(|e| anyhow!("diff: {e:?}"))?;
    Ok(dmp.patch_to_text(&p))
}

/// All versions of a post, oldest first, the current body last.
pub fn versions(p: &Post) -> Result<Vec<String>, String> {
    let dmp = DiffMatchPatch::new();
    let mut cur = p.body.clone();
    let mut out = vec![cur.clone()];
    for (_, patch) in p.patches.iter().rev() {
        let ps = dmp
            .patch_from_text::<Compat>(patch)
            .map_err(|e| format!("bad patch: {e:?}"))?;
        cur = dmp
            .patch_apply(&ps, &cur)
            .map_err(|e| format!("patch: {e:?}"))?
            .0;
        out.push(cur.clone());
    }
    out.reverse();
    Ok(out)
}

/// Frees a deleted post's pictures in their buckets (best effort).
pub async fn free_files(api: &Api, files: &BTreeMap<String, (u64, u64)>) {
    let mut by: BTreeMap<String, Vec<(u64, u64)>> = BTreeMap::new();
    for (k, seg) in files {
        if let Some((_, b)) = k.split_once('@') {
            by.entry(b.to_string()).or_default().push(*seg);
        }
    }
    for (b, segs) in by {
        if let Ok(p) = candid::Principal::from_text(&b) {
            let _ = api.bucket_free(&p, segs).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_roundtrip() {
        let old = "hello world";
        let new = "hello brave new world";
        let p = Post {
            body: new.into(),
            patches: vec![(0, patch(new, old).unwrap())],
            ..Default::default()
        };
        assert_eq!(
            versions(&p).unwrap(),
            vec![old.to_string(), new.to_string()]
        );
    }
}
