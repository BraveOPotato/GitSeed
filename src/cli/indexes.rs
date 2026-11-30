//! `gitseed index …`
use super::*;
use crate::prelude::*;
use crate::index;
use std::sync::Arc;

pub(crate) async fn index_cmd(op: IndexOp) -> Result<()> {
    match op {
        IndexOp::Follow { key, from, archive } => {
            let net = net()?;
            let (key, from) = if is_hex(&key, 64) { (key, from) } else { (index::key_from_source(&net, &key)?, std::iter::once(key).chain(from).collect()) };
            index::follow(&key, from.clone(), archive)?;
            println!("following index {} ({key})", fpr(&key));
            if !is_hex(&from.first().cloned().unwrap_or_default(), 64) && !from.is_empty() {
                println!("note: the key came from {} — compare its fingerprint with one the index operator published elsewhere", from[0]);
            }
            let f = index::Follows::current().index.into_iter().find(|f| f.key == key).unwrap();
            println!("{}", index::update(&net, &f).await?);
        }
        IndexOp::Unfollow { key } => {
            index::unfollow(&key)?;
            println!("unfollowed; its projects stay in your catalog until `gitseed gc`");
        }
        IndexOp::List => {
            for f in index::Follows::current().index {
                let d: Option<Dump> = read_json(&index::local_dir(&f.key).join("dump.json")).ok().flatten();
                println!("{}  {}  {}{}", fpr(&f.key), d.map(|d| format!("dump of {} ({} files)", fmt_time(d.seq), d.files.len())).unwrap_or_else(|| "not downloaded yet".into()), f.sources.join(" "), if f.archive { "  [archive: seeding its projects]" } else { "" });
            }
        }
        IndexOp::Update => {
            let net = net()?;
            for l in index::sync_follows(&net, &mut Default::default()).await {
                println!("{l}");
            }
        }
        IndexOp::Search { query } => {
            let q = query.join(" ");
            let mut n = 0;
            for f in index::Follows::current().index {
                let db = index::local_dir(&f.key).join("index.sqlite");
                if db.exists() {
                    for (a, d) in index::query(&db, &q)? {
                        n += 1;
                        println!("{a}\n    {d}   (from index {})", fpr(&f.key));
                    }
                }
            }
            if n == 0 {
                println!("no matches in followed indexes (`gitseed index follow <key>`; `gitseed search` also covers your own projects)");
            }
        }
        IndexOp::Mirror { key, from, listen, archive } => {
            let net = Arc::new(net()?);
            let (key, from) = if is_hex(&key, 64) { (key, from) } else { (index::key_from_source(&net, &key)?, std::iter::once(key).chain(from).collect()) };
            index::mirror(net, index::IndexFollow { key, sources: from, archive }, &listen).await?;
        }
    }
    Ok(())
}
