// Older archives stored only unified diffs. Metadata lists in those diffs are
// lossy, so only the chapter files are eligible for a legacy restore.
use crate::{Ao3Project, Chapter};
use std::collections::BTreeMap;
use uuid::Uuid;

fn range(raw: &str) -> Option<(usize, usize)> {
    let (start, len) = raw.split_once(',').unwrap_or((raw, "1"));
    let start: usize = start.parse().ok()?;
    let len: usize = len.parse().ok()?;
    Some((
        if len == 0 {
            start
        } else {
            start.checked_sub(1)?
        },
        len,
    ))
}

fn apply(old: &str, patch: &str) -> Option<String> {
    let mut source = old.split_inclusive('\n');
    let mut lines = patch.split_inclusive('\n').peekable();
    let mut out = String::new();
    let (mut read, mut written) = (0usize, 0usize);
    while let Some(header) = lines.next() {
        let header = header.strip_prefix("@@ -")?.split_once(" @@")?.0;
        let (before, after) = header.split_once(" +")?;
        let (start, mut take) = range(before)?;
        let (target, mut put) = range(after)?;
        for _ in 0..start.checked_sub(read)? {
            out.push_str(source.next()?);
            read += 1;
            written += 1;
        }
        if written != target {
            return None;
        }
        while take != 0 || put != 0 {
            let line = lines.next()?;
            let kind = *line.as_bytes().first()?;
            let mut text = line.get(1..)?;
            if lines
                .peek()
                .is_some_and(|line| line.trim_end() == "\\ No newline at end of file")
            {
                lines.next();
                text = text.strip_suffix('\n')?;
            }
            if !matches!(kind, b' ' | b'+' | b'-') {
                return None;
            }
            if kind != b'+' {
                take = take.checked_sub(1)?;
                if source.next()? != text {
                    return None;
                }
                read += 1;
            }
            if kind != b'-' {
                put = put.checked_sub(1)?;
                out.push_str(text);
                written += 1;
            }
        }
    }
    out.extend(source);
    Some(out)
}

pub(super) fn reconstruct(project: &Ao3Project, hash: &str) -> Option<Vec<Chapter>> {
    let mut files = BTreeMap::<&str, String>::new();
    let mut parent = None;
    for id in project
        .history_log
        .lines()
        .rev()
        .filter_map(|line| line.strip_prefix("commit "))
    {
        let diff = project.snapshot_diffs.get(id)?;
        let (headers, body) = diff.split_once("\n\n")?;
        if headers.lines().next()?.strip_prefix("# Snapshot: ")?.trim() != id
            || headers
                .lines()
                .find_map(|line| line.strip_prefix("# Parent:"))
                .map(str::trim)
                != parent
            || headers.lines().any(|line| line.starts_with("# Format:"))
        {
            return None;
        }
        parent = Some(id);
        let mut rest = body;
        while !rest.is_empty() {
            let (old, rem) = rest.split_once('\n')?;
            let (new, rem) = rem.split_once('\n')?;
            let path = old.strip_prefix("--- a/")?;
            if new.strip_prefix("+++ b/")? != path || !rem.starts_with("@@ ") {
                return None;
            }
            let end = rem.find("\n--- a/").map_or(rem.len(), |pos| pos + 1);
            let (patch, next) = rem.split_at(end);
            rest = next;
            if !path.starts_with("chapters/") {
                continue;
            }
            let previous = files.get(path).map_or("", String::as_str);
            let content = apply(previous, patch)?;
            if content.is_empty() {
                files.remove(path);
            } else {
                files.insert(path, content);
            }
        }
        if id == hash {
            break;
        }
    }
    if parent != Some(hash) || files.is_empty() {
        return None;
    }

    let mut ordered = BTreeMap::new();
    for (path, content) in files {
        let index = path
            .strip_prefix("chapters/")?
            .split_once('_')?
            .0
            .parse::<usize>()
            .ok()?
            .checked_sub(1)?;
        let (title, html) = content.strip_prefix("<!-- Title: ")?.split_once(" -->\n")?;
        if ordered
            .insert(index, (title.to_string(), html.to_string()))
            .is_some()
        {
            return None;
        }
    }
    ordered
        .into_iter()
        .enumerate()
        .map(|(position, (index, (title, html)))| {
            if index != position {
                return None;
            }
            let id = project
                .chapters
                .get(index)
                .filter(|ch| ch.title == title)
                .map_or_else(Uuid::new_v4, |ch| ch.id);
            Some(Chapter::with_id(id, title, position as i32, html))
        })
        .collect()
}
