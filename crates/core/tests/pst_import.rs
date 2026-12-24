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

//! Regression tests for the `.pst` importer's folder/item filtering and
//! RFC 5322 conversion (synthetic files built with craft-pst's test writer).

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use bichon_core::import::pst::{count_pst_messages, PstDocument, PstItem};
use craft_pst::test_writer::{
    AttachSpec, FileSpec, FolderSpec, Layout, MessageSpec, Value, binary, build, int32, unicode,
};
use craft_pst::{Encryption, Format};
use mail_parser::MessageParser;

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

const DELIVERED: u64 = 132_854_688_000_000_000;

fn temp_pst(bytes: &[u8]) -> PathBuf {
    let n = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "bichon-pst-test-{}-{}.pst",
        std::process::id(),
        n
    ));
    std::fs::write(&path, bytes).expect("write test pst");
    path
}

fn note(subject: &str, body: &str) -> MessageSpec {
    MessageSpec {
        class: "IPM.Note".into(),
        subject: subject.into(),
        body: body.into(),
        read: true,
        delivered: DELIVERED,
        ..Default::default()
    }
}

fn collect(doc: &mut PstDocument, folder_index: usize) -> Vec<Vec<u8>> {
    let mut items = Vec::new();
    doc.read_folder(folder_index, &mut |item| {
        items.push(item);
        true
    })
    .expect("read folder");
    items
        .into_iter()
        .map(|item| match item {
            PstItem::Message(bytes) => bytes,
            PstItem::Unreadable(why) => panic!("unexpected unreadable item: {why}"),
        })
        .collect()
}

#[test]
fn imports_mail_only_and_preserves_headers_and_attachments() {
    let mut rich = note("Unicode 测试邮件 — Café quarterly", "Hello 你好,\r\nplain body.");
    rich.recipients = vec![
        ("Ada Fernsby".into(), "ada@example.org".into(), 1),
        ("Bram Okonjo".into(), "bram@example.org".into(), 2),
    ];
    let mut inner = note("Forwarded inner 中文", "Inner body text");
    inner.recipients = vec![("Dee Halloran".into(), "dee@example.org".into(), 1)];
    rich.attachments = vec![
        AttachSpec::File {
            name: "figures.csv".into(),
            mime: "text/csv".into(),
            data: b"a,b\n1,2\n".to_vec(),
        },
        AttachSpec::Message(Box::new(inner)),
    ];
    rich.extra = vec![
        (0x3FDE, int32(65001)),
        (
            0x1013,
            binary("<html><body><p>Hello <b>你好</b> caf\u{e9}</p></body></html>".as_bytes()),
        ),
        (0x1035, unicode("<msgid-1@example.org>")),
        (0x1039, unicode("<ref1@example.org>")),
        (0x1042, unicode("<prev@example.org>")),
        (0x0042, unicode("Ada Fernsby")),
        (0x5D02, unicode("ada@example.org")),
    ];

    let mut transport = note("Property Subject", "transport body");
    transport.recipients = vec![("To Person".into(), "to@example.org".into(), 1)];
    transport.extra = vec![(
        0x007D,
        unicode(
            "Received: from mx.example.org by mx2.example.org;\r\n\tTue, 1 Mar 2022 10:00:00 +0000\r\nFrom: Transport Sender <transport@example.org>\r\nTo: Dest Person <dest@example.org>\r\nSubject: Transport Subject\r\nDate: Tue, 01 Mar 2022 10:00:00 +0000\r\nMessage-ID: <transport-1@example.org>\r\n",
        ),
    )];

    let mut draft = note("Draft unsent", "draft body");
    draft.read = false;
    draft.extra = vec![(0x0E07, int32(0x08))];

    let mut appointment = note("Appointment in inbox", "when?");
    appointment.class = "IPM.Appointment".into();

    let mut html_only = note("HTML only 邮件", "");
    html_only.extra = vec![
        (0x3FDE, int32(65001)),
        (
            0x1013,
            binary("<html><body><h1>HTML only</h1><p>caf\u{e9}</p></body></html>".as_bytes()),
        ),
    ];

    let mut calendar_item = note("Team meeting", "calendar body");
    calendar_item.class = "IPM.Appointment".into();

    let spec = FileSpec {
        layout: Layout::new(Format::Unicode, Encryption::Permute),
        password: None,
        password_ansi: false,
        name: "Personal Folders".into(),
        folders: vec![
            FolderSpec {
                name: "Inbox".into(),
                class: Some("IPF.Note".into()),
                messages: vec![rich, transport, draft, appointment, html_only],
                children: vec![FolderSpec {
                    name: "Projects".into(),
                    class: Some("IPF.Note".into()),
                    messages: vec![note("Sub folder message", "sub body")],
                    children: vec![],
                }],
            },
            FolderSpec {
                name: "Calendar".into(),
                class: Some("IPF.Appointment".into()),
                messages: vec![calendar_item],
                children: vec![],
            },
            FolderSpec {
                name: "Deleted Items".into(),
                class: Some("IPF.Note".into()),
                messages: vec![note("Deleted but mail", "deleted body")],
                children: vec![],
            },
        ],
        named: vec![],
        named_strings: vec![],
    };
    let path = temp_pst(&build(&spec));
    // Count matches what the importer emits (the draft is excluded even
    // though its unsent flag is only stored on the message properties).
    assert_eq!(count_pst_messages(&path).expect("count"), 5);

    let mut doc = PstDocument::open(&path).expect("open pst");
    let folders: Vec<&str> = doc.folders().iter().map(|f| f.name.as_str()).collect();
    assert_eq!(folders, vec!["Inbox", "Inbox/Projects", "Deleted Items"]);

    // Inbox: rich + transport + html_only; draft and IPM.Appointment skipped.
    let inbox = collect(&mut doc, 0);
    assert_eq!(inbox.len(), 3);

    let m0 = MessageParser::default().parse(&inbox[0]).expect("parse eml");
    assert_eq!(
        m0.subject(),
        Some("Unicode 测试邮件 — Café quarterly")
    );
    assert_eq!(
        m0.from().and_then(|l| l.first()).and_then(|m| m.name()),
        Some("Ada Fernsby")
    );
    assert_eq!(
        m0.to().and_then(|l| l.first()).and_then(|m| m.name()),
        Some("Ada Fernsby")
    );
    let plain = m0.text_bodies().next().unwrap_or_default();
    assert!(plain.contains("你好"), "plain body: {plain}");
    let html = m0.html_bodies().next().unwrap_or_default();
    assert!(html.contains("你好"), "html body: {html}");
    let names: Vec<String> = m0
        .attachments()
        .filter_map(|a| a.attachment_name().map(str::to_string))
        .collect();
    assert!(names.iter().any(|n| n == "figures.csv"), "attachments: {names:?}");
    let raw0 = String::from_utf8_lossy(&inbox[0]);
    assert!(raw0.contains("msgid-1@example.org"));
    assert!(!raw0.contains("<<msgid-1@example.org>>"));
    assert!(raw0.contains("message/rfc822"));

    let m1 = MessageParser::default().parse(&inbox[1]).expect("parse eml");
    assert_eq!(m1.subject(), Some("Transport Subject"));
    assert_eq!(
        m1.from().and_then(|l| l.first()).and_then(|m| m.address()),
        Some("transport@example.org")
    );
    assert_eq!(
        m1.from().and_then(|l| l.first()).and_then(|m| m.name()),
        Some("Transport Sender")
    );
    assert_eq!(
        m1.to().and_then(|l| l.first()).and_then(|m| m.address()),
        Some("dest@example.org")
    );
    let raw1 = String::from_utf8_lossy(&inbox[1]);
    assert!(raw1.contains("Received: from mx.example.org"));

    let m2 = MessageParser::default().parse(&inbox[2]).expect("parse eml");
    assert_eq!(m2.subject(), Some("HTML only 邮件"));
    let html2 = m2.html_bodies().next().unwrap_or_default();
    assert!(html2.contains("HTML only"), "html: {html2}");

    let projects = collect(&mut doc, 1);
    assert_eq!(projects.len(), 1);
    let deleted = collect(&mut doc, 2);
    assert_eq!(deleted.len(), 1);

    let _ = std::fs::remove_file(&path);
}

#[test]
fn decodes_ansi_code_page_subject_and_body() {
    // GBK bytes for 中文主题 and 你好，世界.
    let gbk_subject = vec![0xD6, 0xD0, 0xCE, 0xC4, 0xD6, 0xF7, 0xCC, 0xE2];
    let gbk_body = vec![0xC4, 0xE3, 0xBA, 0xC3, 0xA3, 0xAC, 0xCA, 0xC0, 0xBD, 0xE7];
    let mut msg = note("placeholder", "placeholder");
    msg.extra = vec![
        (0x3FDE, int32(936)),
        (
            0x0037,
            Value {
                ty: 0x001E,
                bytes: gbk_subject,
            },
        ),
        (
            0x1000,
            Value {
                ty: 0x001E,
                bytes: gbk_body,
            },
        ),
    ];
    let spec = FileSpec {
        layout: Layout::new(Format::Ansi, Encryption::Permute),
        password: None,
        password_ansi: false,
        name: "Personal Folders".into(),
        folders: vec![FolderSpec {
            name: "Inbox".into(),
            class: Some("IPF.Note".into()),
            messages: vec![msg],
            children: vec![],
        }],
        named: vec![],
        named_strings: vec![],
    };
    let path = temp_pst(&build(&spec));
    let mut doc = PstDocument::open(&path).expect("open pst");
    let inbox = collect(&mut doc, 0);
    assert_eq!(inbox.len(), 1);
    let parsed = MessageParser::default().parse(&inbox[0]).expect("parse eml");
    assert_eq!(parsed.subject(), Some("中文主题"));
    let text = parsed.text_bodies().next().unwrap_or_default();
    assert!(text.contains("你好，世界"), "text: {text}");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn password_protected_pst_is_rejected_with_clear_message() {
    let spec = FileSpec {
        layout: Layout::new(Format::Unicode, Encryption::Permute),
        password: Some("secret".into()),
        password_ansi: false,
        name: "Personal Folders".into(),
        folders: vec![FolderSpec {
            name: "Inbox".into(),
            class: Some("IPF.Note".into()),
            messages: vec![note("Password protected", "body")],
            children: vec![],
        }],
        named: vec![],
        named_strings: vec![],
    };
    let path = temp_pst(&build(&spec));
    let err = match PstDocument::open(&path) {
        Ok(_) => panic!("password protected PST must be rejected"),
        Err(e) => format!("{e:?}"),
    };
    assert!(
        err.contains("password protected"),
        "unexpected error: {err}"
    );
    let _ = std::fs::remove_file(&path);
}
