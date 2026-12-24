//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use bichon_core::import::pst::{encode_eml_base64, PstDocument, PstItem};
use dialoguer::theme::ColorfulTheme;
use dialoguer::{Confirm, Input};
use reqwest::Client;

use crate::api::sender::{print_import_summary, send_batch_request, BatchOutcome, BatchPolicy};
use crate::BichonCliConfig;

pub async fn handle_pst_import(config: &BichonCliConfig, account_id: u64, theme: &ColorfulTheme) {
    let path_str: String = Input::with_theme(theme)
        .with_prompt("Enter the path to your SINGLE .pst file")
        .validate_with(|input: &String| {
            let p = std::path::Path::new(input);
            if !p.exists() {
                return Err("The specified path does not exist.");
            }

            if !p.is_file() {
                return Err("PST mode requires a SINGLE file, not a directory.");
            }
            let is_pst = p
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("pst"))
                .unwrap_or(false);

            if !is_pst {
                return Err("The selected file must have a .pst extension.");
            }

            Ok(())
        })
        .interact_text()
        .unwrap();

    let pst_path = std::path::PathBuf::from(path_str);

    println!(
        "\n{} Ready to process PST file: {}",
        console::style("✔").green(),
        console::style(pst_path.display()).cyan()
    );

    if let Ok(meta) = std::fs::metadata(&pst_path) {
        let size_mb = meta.len() as f64 / 1024.0 / 1024.0;
        println!(
            "{}",
            console::style(format!("PST File Size: {:.1} MB", size_mb)).dim()
        );
    }

    if Confirm::with_theme(theme)
        .with_prompt("Start importing emails from this PST?")
        .default(true)
        .interact()
        .unwrap()
    {
        parse_pst(pst_path, config, account_id).await;
    } else {
        println!("{}", console::style("Operation cancelled by user.").red());
    }
}

async fn parse_pst(pst_path: PathBuf, config: &BichonCliConfig, account_id: u64) {
    let client = Client::new();

    let mut doc = match PstDocument::open(&pst_path) {
        Ok(doc) => doc,
        Err(e) => {
            println!(
                "{} Failed to open PST file: {}",
                console::style("✘").red(),
                console::style(format!("{e:?}")).dim()
            );
            return;
        }
    };

    let totals = Rc::new(RefCell::new(BatchOutcome::default()));
    let policy = Rc::new(RefCell::new(BatchPolicy::new()));

    let folder_count = doc.folders().len();
    for folder_index in 0..folder_count {
        let folder_name = doc.folders()[folder_index].name.clone();
        println!(
            "{} {}",
            console::style("📁 Folder:").dim(),
            console::style(&folder_name).cyan()
        );

        let mut items = Vec::new();
        if let Err(e) = doc.read_folder(folder_index, &mut |item| {
            items.push(item);
            true
        }) {
            eprintln!("  {} {e:?}", console::style("⚠").yellow());
            continue;
        }

        let mut emls_batch = Vec::new();
        for item in items {
            match item {
                PstItem::Message(bytes) => {
                    emls_batch.push(encode_eml_base64(&bytes));
                    if emls_batch.len() >= policy.borrow().limit() {
                        let batch = std::mem::take(&mut emls_batch);
                        send_to_bichon(
                            &client,
                            config,
                            account_id,
                            &folder_name,
                            batch,
                            &totals,
                            &policy,
                        )
                        .await;
                    }
                }
                PstItem::Unreadable(why) => {
                    eprintln!("  {} {why}", console::style("⚠").yellow());
                }
            }
        }

        if !emls_batch.is_empty() {
            send_to_bichon(
                &client,
                config,
                account_id,
                &folder_name,
                emls_batch,
                &totals,
                &policy,
            )
            .await;
        }
    }

    print_import_summary(&totals.borrow());
}

async fn send_to_bichon(
    client: &Client,
    config: &BichonCliConfig,
    account_id: u64,
    folder_path: &str,
    emls: Vec<String>,
    totals: &Rc<RefCell<BatchOutcome>>,
    policy: &Rc<RefCell<BatchPolicy>>,
) {
    let outcome = send_batch_request(client, config, account_id, folder_path, emls).await;
    policy.borrow_mut().observe(&outcome);
    totals.borrow_mut().merge(outcome);
}
