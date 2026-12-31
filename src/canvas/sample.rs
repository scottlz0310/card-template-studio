//! 項目値の欄に出す見本の文字。テンプレート（`.TPL`）には保存しない、画面だけの表示。

use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// 見本の日付の形式。本体の「アルバムの日付表示設定」はアルバム全体の設定で、テンプレートには
/// 保存されない（`docs/MECHANICS.md`）ので、枠に収まるかを確かめるためだけに使う
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DateFormat {
    #[default]
    Slash,
    Hyphen,
    Dot,
    Kanji,
    Reiwa,
    ReiwaPadded,
    ReiwaShortDot,
    ReiwaShortKanji,
}

impl DateFormat {
    pub const ALL: [Self; 8] = [
        Self::Slash,
        Self::Hyphen,
        Self::Dot,
        Self::Kanji,
        Self::Reiwa,
        Self::ReiwaPadded,
        Self::ReiwaShortDot,
        Self::ReiwaShortKanji,
    ];

    /// 選択肢の文字。実際の見え方が分かるように、撮影年月日の見本をそのまま使う
    pub fn label(self) -> String {
        self.format(SHOT_DATE)
    }

    fn format(self, SampleDate { year, month, day }: SampleDate) -> String {
        let reiwa = year - REIWA_OFFSET;
        match self {
            Self::Slash => format!("{year}/{month:02}/{day:02}"),
            Self::Hyphen => format!("{year}-{month:02}-{day:02}"),
            Self::Dot => format!("{year}.{month:02}.{day:02}"),
            Self::Kanji => format!("{year}年{month:02}月{day:02}日"),
            Self::Reiwa => format!("令和{reiwa}年{month}月{day}日"),
            Self::ReiwaPadded => format!("令和{reiwa:02}年{month:02}月{day:02}日"),
            Self::ReiwaShortDot => format!("R{reiwa}.{month}.{day}"),
            Self::ReiwaShortKanji => format!("R{reiwa}年{month}月{day}日"),
        }
    }
}

/// 令和 1 年 = 2019 年。見本の日付はすべて令和なので、ほかの元号は扱わない
const REIWA_OFFSET: u32 = 2018;

#[derive(Clone, Copy)]
struct SampleDate {
    year: u32,
    month: u32,
    day: u32,
}

const fn date(year: u32, month: u32, day: u32) -> SampleDate {
    SampleDate { year, month, day }
}

const SHOT_DATE: SampleDate = date(2026, 11, 9);

/// 本体の「アルバムの日付表示設定」の対象になる項目の、見本の日付
fn sample_date(field: &str) -> Option<SampleDate> {
    match field {
        "撮影年月日" | "ファイル更新日付" | "Exif撮影日付" => Some(SHOT_DATE),
        "工期開始日" => Some(date(2026, 4, 1)),
        "工期終了日" => Some(date(2027, 3, 31)),
        _ => None,
    }
}

/// 項目値の見本文字
pub(super) fn sample_value(field: &str, date_format: DateFormat) -> Cow<'static, str> {
    if let Some(d) = sample_date(field) {
        return date_format.format(d).into();
    }
    match field {
        "写真タイトル" => "床掘状況",
        "撮影箇所" => "No.12+5.0",
        "工種" => "道路土工",
        "種別" => "掘削工",
        "細別" => "掘削",
        "請負者説明文" => "設計通り施工",
        "施工管理値" => "規格値 ±50 / 実測 +12",
        "工事名称" => "国道○号舗装修繕工事",
        "発注年度" => "2026",
        "工事番号" => "20260001",
        "工事実績システム登録番号" => "12345678K",
        "工事分野" => "道路",
        "工事業種" => "土木一式工事",
        "工種1" => "舗装工事",
        "発注者-大分類" => "国土交通省",
        "工事担当課" => "工務課",
        "受注者名" => "○○建設株式会社",
        "工事内容" => "舗装打換え工 L=200m",
        _ => "（データ）",
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_fields_follow_the_selected_format() {
        // (形式, 撮影年月日 = 2026-11-09, 工期開始日 = 2026-04-01, 工期終了日 = 2027-03-31)
        let cases = [
            (DateFormat::Slash, "2026/11/09", "2026/04/01", "2027/03/31"),
            (DateFormat::Hyphen, "2026-11-09", "2026-04-01", "2027-03-31"),
            (DateFormat::Dot, "2026.11.09", "2026.04.01", "2027.03.31"),
            (
                DateFormat::Kanji,
                "2026年11月09日",
                "2026年04月01日",
                "2027年03月31日",
            ),
            (
                DateFormat::Reiwa,
                "令和8年11月9日",
                "令和8年4月1日",
                "令和9年3月31日",
            ),
            (
                DateFormat::ReiwaPadded,
                "令和08年11月09日",
                "令和08年04月01日",
                "令和09年03月31日",
            ),
            (DateFormat::ReiwaShortDot, "R8.11.9", "R8.4.1", "R9.3.31"),
            (
                DateFormat::ReiwaShortKanji,
                "R8年11月9日",
                "R8年4月1日",
                "R9年3月31日",
            ),
        ];
        assert_eq!(cases.map(|c| c.0), DateFormat::ALL, "全部の形式を確かめる");
        for (f, shot, start, end) in cases {
            for field in ["撮影年月日", "ファイル更新日付", "Exif撮影日付"] {
                assert_eq!(sample_value(field, f), shot, "{field} {f:?}");
            }
            assert_eq!(sample_value("工期開始日", f), start, "{f:?}");
            assert_eq!(sample_value("工期終了日", f), end, "{f:?}");
            assert_eq!(f.label(), shot, "選択肢は見本と同じ文字");
        }
    }

    #[test]
    fn other_fields_ignore_the_date_format() {
        for f in DateFormat::ALL {
            assert_eq!(sample_value("写真タイトル", f), "床掘状況");
            assert_eq!(sample_value("工事名称", f), "国道○号舗装修繕工事");
            assert_eq!(sample_value("発注年度", f), "2026");
            assert_eq!(sample_value("未知の項目", f), "（データ）");
        }
    }

    #[test]
    fn every_selectable_field_has_a_sample() {
        for f in crate::doc::KNOWN_FIELDS
            .iter()
            .chain(crate::doc::CONSTRUCTION_FIELDS)
        {
            assert!(!sample_value(f, DateFormat::default()).is_empty(), "{f}");
        }
    }
}
