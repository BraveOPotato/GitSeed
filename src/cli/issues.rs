//! `gitseed issue …` and `gitseed patch …`
use super::*;
use crate::prelude::*;
use crate::{collab, ops};

/// The project issues/patches belong to: an explicit address, or this checkout's.
pub(crate) fn collab_addr(address: Option<&str>) -> Result<Address> {
    ops::addr_or_cwd(address)
}

pub(crate) async fn issue_cmd(op: IssueOp) -> Result<()> {
    let repo = collab::repo_here();
    let need_repo = || repo.clone().ok_or_else(|| anyhow!("run this inside a git checkout of the project (your clone or fork)"));
    match op {
        IssueOp::New { title, message } => println!("opened issue {}", collab::new_issue(&need_repo()?, &title, &message, None)?),
        IssueOp::Comment { id, message } => collab::comment(&need_repo()?, &id, &message, None)?,
        IssueOp::Close { id, message } => collab::comment(&need_repo()?, &id, &message, Some("closed"))?,
        IssueOp::Reopen { id, message } => collab::comment(&need_repo()?, &id, &message, Some("open"))?,
        IssueOp::List { address, all } => {
            let all_issues = collab::gather(&net()?, repo.as_deref(), &collab_addr(address.as_deref())?).await?;
            collab::print_list(&all_issues, all, None);
        }
        IssueOp::Show { id, address } => {
            let all_issues = collab::gather(&net()?, repo.as_deref(), &collab_addr(address.as_deref())?).await?;
            collab::print_issue(collab::find(&all_issues, &id)?);
        }
    }
    Ok(())
}

pub(crate) async fn patch_cmd(op: PatchOp) -> Result<()> {
    let repo = collab::repo_here();
    match op {
        PatchOp::Send { range, title, message } => {
            let r = repo.ok_or_else(|| anyhow!("run this inside your checkout"))?;
            println!("recorded patch {}", collab::send_patch(&r, &range, title.as_deref(), &message)?);
        }
        PatchOp::List { address, all } => {
            let all_issues = collab::gather(&net()?, repo.as_deref(), &collab_addr(address.as_deref())?).await?;
            collab::print_list(&all_issues, all, Some("patch"));
        }
        PatchOp::Apply { id, address } => {
            let r = repo.ok_or_else(|| anyhow!("run this inside the checkout to apply to"))?;
            let all_issues = collab::gather(&net()?, Some(&r), &collab_addr(address.as_deref())?).await?;
            let it = collab::find(&all_issues, &id)?;
            println!("applying {} \"{}\" by {} (from {})", it.id, it.title, it.author, it.from.join(", "));
            collab::apply_patch(&r, it)?;
            println!("applied. Review with `git log -p` before publishing.");
        }
    }
    Ok(())
}

/// Collaboration: issues, patches, GitHub migration.
pub(crate) async fn run_collab(cmd: Cmd) -> Result<()> {
    match cmd {
        Cmd::Issue { op } => issue_cmd(op).await?,
        Cmd::Patch { op } => patch_cmd(op).await?,
        Cmd::ImportGithub { repo } => {
            let here = ops::repo_root(&std::env::current_dir()?)?;
            let n = collab::import_github(&net()?, &here, &repo)?;
            println!("imported {n} issues and pull requests onto the gitseed/issues branch");
            println!("\nAdd this to the README on GitHub so people can find the uncensorable copy:\n\n  This project is also published on gitseed: `gitseed clone {}`", ops::addr_or_cwd(None).map(|a| a.to_string()).unwrap_or_else(|_| "gitseed://<your key>/<name>".into()));
        }
        _ => unreachable!("routed by cli::run"),
    }
    Ok(())
}
