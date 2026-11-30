//! Getting and checking code: clone, pull, verify, search, forks.
use super::*;
use crate::prelude::*;
use crate::{collab, ops};

/// Getting and checking code: clone, pull, verify, search, forks.
pub(crate) async fn run_get(cmd: Cmd) -> Result<()> {
    match cmd {
        Cmd::Clone { address, dir, refs, trust_new_key } => {
            let net = net()?;
            ops::clone(&net, &Address::parse(&address)?, dir, &refs, trust_new_key).await?;
        }
        Cmd::Pull { yes, now } => {
            let net = net()?;
            ops::pull(&net, &ops::repo_root(&std::env::current_dir()?)?, yes, now).await?;
        }
        Cmd::Verify { address, refs, json } => {
            let a = ops::addr_or_cwd(address.as_deref())?;
            let net = net()?;
            let o = ops::verify(&net, &a, &refs, json).await?;
            if o != ops::Outcome::Ok {
                std::process::exit(o.code());
            }
        }
        Cmd::VerifyFile { address, file } => {
            let net = net()?;
            let check = ops::verify_file(&net, &Address::parse(&address)?, &file).await?;
            print!("{}", check.report());
            if check.outcome != ops::Outcome::Ok {
                std::process::exit(check.outcome.code());
            }
        }
        Cmd::Search { query } => {
            let q = query.join(" ");
            let res = search(&q);
            if res.is_empty() {
                println!("no matches (try `gitseed import <mirror>` to learn more projects)");
            }
            let mut by_pid: std::collections::BTreeMap<String, usize> = Default::default();
            for (_, m) in &res {
                *by_pid.entry(m.project_id()).or_default() += 1;
            }
            for (a, m) in res {
                let trusted = load_pin(&a)?.is_some_and(|p| p.trusted);
                let n = by_pid[&m.project_id()];
                println!(
                    "{}  {}{}{}\n    {}\n    {}\n",
                    a.name,
                    fpr(&a.root),
                    if trusted { "  [trusted]" } else { "" },
                    if n > 1 { format!("  [{n} publishers of this code]") } else { String::new() },
                    m.description,
                    a
                );
            }
        }
        Cmd::Forks { address } => print!("{}", collab::forks(&net()?, &ops::addr_or_cwd(address.as_deref())?).await?.report()),
        Cmd::PullFrom { address, branch } => {
            let repo = ops::repo_root(&std::env::current_dir()?)?;
            collab::pull_from(&net()?, &repo, &Address::parse(&address)?, &branch).await?;
        }
        _ => unreachable!("routed by cli::run"),
    }
    Ok(())
}
