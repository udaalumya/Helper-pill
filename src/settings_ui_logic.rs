use crate::pill_logic::{resolve_palette_glass, PillPalette, AMBER_ACCENT_RGB};
use crate::settings::{
    AccentMode, HoverDelay, OpenMode, PillOpacity, PillSize, Settings, ThemeMode,
};

pub const SIDEBAR_WIDTH_DIP: f32 = 180.0;
pub const CONTENT_PAD_DIP: f32 = 24.0;
pub const CARD_HEIGHT_DIP: f32 = 72.0;
pub const CARD_GAP_DIP: f32 = 12.0;
pub const CONTROL_RIGHT_PAD_DIP: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    General,
    Behaviour,
    Appearance,
}

impl SettingsCategory {
    pub const ALL: [SettingsCategory; 3] = [
        SettingsCategory::General,
        SettingsCategory::Behaviour,
        SettingsCategory::Appearance,
    ];

    pub fn title(self) -> &'static str {
        match self {
            SettingsCategory::General => "General",
            SettingsCategory::Behaviour => "Behaviour",
            SettingsCategory::Appearance => "Appearance",
        }
    }

    pub fn card_count(self) -> usize {
        match self {
            SettingsCategory::General => 1,
            SettingsCategory::Behaviour => 4,
            SettingsCategory::Appearance => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusTarget {
    Sidebar(SettingsCategory),
    Card(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsHit {
    SelectCategory(SettingsCategory),
    ToggleCard(usize),
    SelectSegment(usize, usize),
}

pub enum CardControl<'a> {
    Switch(bool),
    Segmented {
        labels: &'a [&'a str],
        selected: usize,
    },
}

pub struct CardView<'a> {
    pub title: &'a str,
    pub description: &'a str,
    pub control: CardControl<'a>,
}

pub fn cards_for_category(category: SettingsCategory, s: &Settings) -> Vec<CardView<'static>> {
    match category {
        SettingsCategory::General => vec![CardView {
            title: "Start with Windows",
            description: "Launch Helper Pill automatically when you sign in",
            control: CardControl::Switch(s.start_with_windows),
        }],
        SettingsCategory::Behaviour => vec![
            CardView {
                title: "Open on",
                description: "Expand the pill on hover or only when clicked",
                control: CardControl::Segmented {
                    labels: &["Hover", "Click"],
                    selected: match s.open_mode {
                        OpenMode::Hover => 0,
                        OpenMode::Click => 1,
                    },
                },
            },
            CardView {
                title: "Delay",
                description: "Timing for opening on hover and closing on leave",
                control: CardControl::Segmented {
                    labels: &["Fast", "Normal", "Relaxed"],
                    selected: match s.delay {
                        HoverDelay::Fast => 0,
                        HoverDelay::Normal => 1,
                        HoverDelay::Relaxed => 2,
                    },
                },
            },
            CardView {
                title: "Hide in fullscreen",
                description: "Hide the pill over fullscreen apps and videos",
                control: CardControl::Switch(s.hide_in_fullscreen),
            },
            CardView {
                title: "Popups",
                description: "Briefly expand on new downloads or USB drives",
                control: CardControl::Switch(s.popups_enabled),
            },
        ],
        SettingsCategory::Appearance => vec![
            CardView {
                title: "Theme",
                description: "Choose dark, light, or follow Windows",
                control: CardControl::Segmented {
                    labels: &["Dark", "Light", "Auto"],
                    selected: match s.theme {
                        ThemeMode::Dark => 0,
                        ThemeMode::Light => 1,
                        ThemeMode::FollowWindows => 2,
                    },
                },
            },
            CardView {
                title: "Accent",
                description: "Color for status dot and active controls",
                control: CardControl::Segmented {
                    labels: &["Amber", "Windows"],
                    selected: match s.accent {
                        AccentMode::Amber => 0,
                        AccentMode::WindowsAccent => 1,
                    },
                },
            },
            CardView {
                title: "Size",
                description: "Scale pill text, buttons, and click areas together",
                control: CardControl::Segmented {
                    labels: &["Small", "Normal", "Large"],
                    selected: match s.size {
                        PillSize::Small => 0,
                        PillSize::Normal => 1,
                        PillSize::Large => 2,
                    },
                },
            },
            CardView {
                title: "Opacity",
                description: "Adjust pill background translucency",
                control: CardControl::Segmented {
                    labels: &["100%", "90%", "80%"],
                    selected: match s.opacity {
                        PillOpacity::Full => 0,
                        PillOpacity::Ninety => 1,
                        PillOpacity::Eighty => 2,
                    },
                },
            },
        ],
    }
}

pub fn control_rect_for_card(win_width_dip: f32, card_idx: usize, is_switch: bool) -> (f32, f32, f32, f32) {
    let card_right = (win_width_dip - CONTENT_PAD_DIP).max(SIDEBAR_WIDTH_DIP + 280.0);
    let card_top = CONTENT_PAD_DIP + 36.0 + (card_idx as f32 * (CARD_HEIGHT_DIP + CARD_GAP_DIP));
    let right = card_right - CONTROL_RIGHT_PAD_DIP;
    if is_switch {
        let top = card_top + (CARD_HEIGHT_DIP - 24.0) / 2.0;
        (right - 46.0, top, right, top + 24.0)
    } else {
        let top = card_top + (CARD_HEIGHT_DIP - 30.0) / 2.0;
        (right - 204.0, top, right, top + 30.0)
    }
}

pub fn hit_test_settings(
    x_dip: f32,
    y_dip: f32,
    win_width_dip: f32,
    category: SettingsCategory,
    settings: &Settings,
) -> Option<SettingsHit> {
    if x_dip < SIDEBAR_WIDTH_DIP {
        for (i, cat) in SettingsCategory::ALL.iter().enumerate() {
            let top = 20.0 + (i as f32 * 42.0);
            if (12.0..=SIDEBAR_WIDTH_DIP - 12.0).contains(&x_dip)
                && (top..=top + 36.0).contains(&y_dip)
            {
                return Some(SettingsHit::SelectCategory(*cat));
            }
        }
        return None;
    }

    let cards = cards_for_category(category, settings);
    for (idx, card) in cards.iter().enumerate() {
        let card_top = CONTENT_PAD_DIP + 36.0 + (idx as f32 * (CARD_HEIGHT_DIP + CARD_GAP_DIP));
        let card_bottom = card_top + CARD_HEIGHT_DIP;
        if !(card_top..=card_bottom).contains(&y_dip) {
            continue;
        }
        match card.control {
            CardControl::Switch(_) => {
                let (l, t, r, b) = control_rect_for_card(win_width_dip, idx, true);
                if (l - 6.0..=r + 6.0).contains(&x_dip) && (t - 6.0..=b + 6.0).contains(&y_dip) {
                    return Some(SettingsHit::ToggleCard(idx));
                }
            }
            CardControl::Segmented { labels, .. } => {
                let (l, t, r, b) = control_rect_for_card(win_width_dip, idx, false);
                if (l..=r).contains(&x_dip) && (t..=b).contains(&y_dip) {
                    let seg_w = (r - l) / labels.len() as f32;
                    let seg_idx = ((x_dip - l) / seg_w).floor() as usize;
                    return Some(SettingsHit::SelectSegment(idx, seg_idx.min(labels.len() - 1)));
                }
            }
        }
    }
    None
}

pub fn next_focus(current: FocusTarget, category: SettingsCategory, forward: bool) -> FocusTarget {
    let mut order = Vec::new();
    for cat in SettingsCategory::ALL {
        order.push(FocusTarget::Sidebar(cat));
    }
    for i in 0..category.card_count() {
        order.push(FocusTarget::Card(i));
    }
    let pos = order.iter().position(|&t| t == current).unwrap_or(0);
    if forward {
        order[(pos + 1) % order.len()]
    } else {
        order[(pos + order.len() - 1) % order.len()]
    }
}

pub fn apply_segment_selection(
    settings: &mut Settings,
    category: SettingsCategory,
    card_idx: usize,
    seg_idx: usize,
) -> bool {
    match (category, card_idx) {
        (SettingsCategory::Behaviour, 0) => {
            settings.open_mode = if seg_idx == 1 {
                OpenMode::Click
            } else {
                OpenMode::Hover
            };
            true
        }
        (SettingsCategory::Behaviour, 1) => {
            settings.delay = match seg_idx {
                0 => HoverDelay::Fast,
                2 => HoverDelay::Relaxed,
                _ => HoverDelay::Normal,
            };
            true
        }
        (SettingsCategory::Appearance, 0) => {
            settings.theme = match seg_idx {
                1 => ThemeMode::Light,
                2 => ThemeMode::FollowWindows,
                _ => ThemeMode::Dark,
            };
            true
        }
        (SettingsCategory::Appearance, 1) => {
            settings.accent = if seg_idx == 1 {
                AccentMode::WindowsAccent
            } else {
                AccentMode::Amber
            };
            true
        }
        (SettingsCategory::Appearance, 2) => {
            settings.size = match seg_idx {
                0 => PillSize::Small,
                2 => PillSize::Large,
                _ => PillSize::Normal,
            };
            true
        }
        (SettingsCategory::Appearance, 3) => {
            settings.opacity = match seg_idx {
                1 => PillOpacity::Ninety,
                2 => PillOpacity::Eighty,
                _ => PillOpacity::Full,
            };
            true
        }
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppearancePreview {
    pub palette: PillPalette,
    pub pill_width_dip: f32,
    pub pill_height_dip: f32,
    pub scale: f32,
    pub opacity_alpha: f32,
}

pub fn compute_appearance_preview(
    settings: &Settings,
    win_is_light: bool,
    win_accent: Option<(f32, f32, f32)>,
    win_glass: bool,
) -> AppearancePreview {
    let is_light = match settings.theme {
        ThemeMode::Dark => false,
        ThemeMode::Light => true,
        ThemeMode::FollowWindows => win_is_light,
    };
    let accent = match settings.accent {
        AccentMode::Amber => AMBER_ACCENT_RGB,
        AccentMode::WindowsAccent => win_accent.unwrap_or(AMBER_ACCENT_RGB),
    };
    let scale = settings.size.scale();
    AppearancePreview {
        palette: resolve_palette_glass(is_light, accent, win_glass),
        pill_width_dip: 148.0 * scale,
        pill_height_dip: 32.0 * scale,
        scale,
        opacity_alpha: settings.opacity.alpha(),
    }
}

pub fn step_card_value(
    settings: &mut Settings,
    category: SettingsCategory,
    card_idx: usize,
    delta: i32,
) -> bool {
    let cards = cards_for_category(category, settings);
    let Some(card) = cards.get(card_idx) else {
        return false;
    };
    match card.control {
        CardControl::Switch(_) => match (category, card_idx) {
            (SettingsCategory::General, 0) => {
                settings.start_with_windows = !settings.start_with_windows;
                true
            }
            (SettingsCategory::Behaviour, 2) => {
                settings.hide_in_fullscreen = !settings.hide_in_fullscreen;
                true
            }
            (SettingsCategory::Behaviour, 3) => {
                settings.popups_enabled = !settings.popups_enabled;
                true
            }
            _ => false,
        },
        CardControl::Segmented { labels, selected } => {
            let len = labels.len() as i32;
            let next = ((selected as i32 + delta).rem_euclid(len)) as usize;
            apply_segment_selection(settings, category, card_idx, next)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_test_sidebar_and_controls() {
        let s = Settings::default();
        assert_eq!(
            hit_test_settings(60.0, 30.0, 720.0, SettingsCategory::General, &s),
            Some(SettingsHit::SelectCategory(SettingsCategory::General))
        );
        assert_eq!(
            hit_test_settings(60.0, 110.0, 720.0, SettingsCategory::General, &s),
            Some(SettingsHit::SelectCategory(SettingsCategory::Appearance))
        );

        let (l, t, r, b) = control_rect_for_card(720.0, 0, true);
        assert_eq!(
            hit_test_settings((l + r) / 2.0, (t + b) / 2.0, 720.0, SettingsCategory::General, &s),
            Some(SettingsHit::ToggleCard(0))
        );
    }

    #[test]
    fn keyboard_navigation_and_stepping_update_settings() {
        let mut s = Settings::default();
        assert!(step_card_value(&mut s, SettingsCategory::Behaviour, 0, 1));
        assert_eq!(s.open_mode, OpenMode::Click);
        assert!(step_card_value(&mut s, SettingsCategory::Appearance, 2, -1));
        assert_eq!(s.size, PillSize::Small);

        let f = next_focus(FocusTarget::Sidebar(SettingsCategory::Appearance), SettingsCategory::Appearance, true);
        assert_eq!(f, FocusTarget::Card(0));
    }

    #[test]
    fn appearance_preview_updates_with_theme_accent_size_and_opacity() {
        let mut s = Settings::default();
        let dark_amber = compute_appearance_preview(&s, false, Some((0.1, 0.5, 0.9)), true);
        assert_eq!(dark_amber.pill_width_dip, 148.0);
        assert_eq!(dark_amber.opacity_alpha, 1.0);

        s.theme = ThemeMode::Light;
        s.accent = AccentMode::WindowsAccent;
        s.size = PillSize::Large;
        s.opacity = PillOpacity::Eighty;
        let light_win = compute_appearance_preview(&s, false, Some((0.1, 0.5, 0.9)), true);
        assert!(light_win.palette.bg.r > 0.8);
        assert!((light_win.palette.accent.b - 0.9).abs() < 0.01);
        assert!(light_win.pill_width_dip > dark_amber.pill_width_dip);
        assert_eq!(light_win.opacity_alpha, 0.80);
    }
}
