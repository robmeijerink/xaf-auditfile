#![allow(clippy::unwrap_used)]

use rust_decimal::Decimal;
use xaf_auditfile::{Auditfile, JournalLine, Side};

const WEBSHOP: &str = include_str!("fixtures/webshop.xaf");

fn read(xml: &str) -> Auditfile {
    Auditfile::from_reader(xml.as_bytes()).unwrap()
}

fn decimal(value: i64) -> Decimal {
    Decimal::new(value, 2)
}

/// The fields of a line as text, so that a whole file can be compared at once.
fn row(line: &JournalLine<'_>) -> String {
    format!(
        "{} {} {} {} {:?} {} {}",
        line.journal_id,
        line.transaction_nr,
        line.date,
        line.account_id,
        line.description,
        line.amount,
        line.side.as_code(),
    )
}

#[test]
fn every_transaction_line_in_document_order() {
    let file = read(WEBSHOP);
    let rows: Vec<_> = file.lines().map(|line| row(&line)).collect();
    assert_eq!(
        rows,
        [
            "VERK 1001 2024-01-10 1300 None 121.00 D",
            "VERK 1001 2024-01-10 8000 None 100.00 C",
            "VERK 1001 2024-01-10 1800 None 21.00 C",
            "VERK 1002 2024-01-20 1300 None 175.50 D",
            "VERK 1002 2024-01-20 8000 Some(\"Producten en verzending\") 150.00 C",
            "VERK 1002 2024-01-20 1800 None 25.50 C",
            "BANK 2001 2024-02-05 1100 None 100.00 D",
            "BANK 2001 2024-02-05 1300 None 100.00 C",
        ]
    );
}

#[test]
fn one_line_per_transaction_line() {
    let file = read(WEBSHOP);
    let expected: usize = file.transactions().map(|(_, t)| t.lines.len()).sum();
    assert_eq!(file.lines().count(), expected);
}

#[test]
fn line_and_transaction_description_are_kept_apart() {
    let file = read(WEBSHOP);
    let lines: Vec<_> = file.lines().collect();

    // Transaction 1001 has a description, its lines do not.
    assert_eq!(lines[0].description, None);
    assert_eq!(lines[0].transaction_description, Some("Webshoporder 5001"));

    // Transaction 1002 has no description, one of its lines does.
    assert_eq!(lines[4].description, Some("Producten en verzending"));
    assert_eq!(lines[4].transaction_description, None);
}

#[test]
fn transaction_date_and_effective_date_are_kept_apart() {
    let xml = WEBSHOP.replacen(
        "<effDate>2024-01-10</effDate>",
        "<effDate>2024-01-12</effDate>",
        1,
    );
    let file = read(&xml);
    let first = file.lines().next().unwrap();
    assert_eq!(first.date.to_string(), "2024-01-10");
    assert_eq!(first.effective_date.to_string(), "2024-01-12");
}

#[test]
fn signed_amount_is_positive_for_debit_and_negative_for_credit() {
    let file = read(WEBSHOP);
    let signed: Vec<_> = file
        .lines()
        .filter(|line| line.transaction_nr == "1001")
        .map(|line| line.signed_amount())
        .collect();
    assert_eq!(signed, [decimal(12_100), decimal(-10_000), decimal(-2_100)]);
    assert_eq!(signed.iter().sum::<Decimal>(), Decimal::ZERO);
}

#[test]
fn negative_amounts_keep_their_sign_and_side() {
    let xml = WEBSHOP.replacen(
        "<amnt>100.00</amnt>\n            <amntTp>D</amntTp>",
        "<amnt>-100.00</amnt>\n            <amntTp>D</amntTp>",
        1,
    );
    let file = read(&xml);
    let line = file
        .lines()
        .find(|line| line.transaction_nr == "2001" && line.side == Side::Debit)
        .unwrap();
    assert_eq!(line.amount, decimal(-10_000));
    assert_eq!(line.signed_amount(), decimal(-10_000));
}

#[test]
fn a_file_without_journals_has_no_lines() {
    let start = WEBSHOP.find("<transactions>").unwrap();
    let end = WEBSHOP.find("</transactions>").unwrap() + "</transactions>".len();
    let xml = format!("{}{}", &WEBSHOP[..start], &WEBSHOP[end..]);
    assert_eq!(read(&xml).lines().count(), 0);
}
