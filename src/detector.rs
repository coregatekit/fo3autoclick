#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaFrame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl RgbaFrame {
    pub fn new(width: u32, height: u32, data: Vec<u8>) -> Self {
        Self { width, height, data }
    }

    pub fn is_valid(&self) -> bool {
        if self.width == 0 || self.height == 0 {
            return false;
        }
        let expected = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|px| px.checked_mul(4));
        matches!(expected, Some(len) if self.data.len() >= len)
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        if !self.is_valid() || x >= self.width || y >= self.height {
            return [0, 0, 0, 0];
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        [
            self.data[idx],
            self.data[idx + 1],
            self.data[idx + 2],
            self.data[idx + 3],
        ]
    }

    pub fn crop(&self, x: u32, y: u32, w: u32, h: u32) -> Self {
        if !self.is_valid() || w == 0 || h == 0 || x >= self.width || y >= self.height {
            return Self::new(0, 0, Vec::new());
        }
        let cw = w.min(self.width - x);
        let ch = h.min(self.height - y);
        let mut out = Vec::with_capacity((cw as usize) * (ch as usize) * 4);
        let src_stride = (self.width as usize) * 4;
        let row_bytes = (cw as usize) * 4;
        for row in 0..ch {
            let start = ((y + row) as usize) * src_stride + (x as usize) * 4;
            out.extend_from_slice(&self.data[start..start + row_bytes]);
        }
        Self::new(cw, ch, out)
    }

    pub fn is_all_black(&self) -> bool {
        if !self.is_valid() {
            return true;
        }
        let byte_len = (self.width as usize) * (self.height as usize) * 4;
        self.data[..byte_len]
            .chunks_exact(4)
            .all(|px| px[0] <= 3 && px[1] <= 3 && px[2] <= 3)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClickTarget {
    pub norm_x: f32,
    pub norm_y: f32,
}

impl ClickTarget {
    pub fn to_client_coords(&self, width: u32, height: u32) -> (i32, i32) {
        let x = (self.norm_x.clamp(0.0, 1.0) * (width as f32)).round() as i32;
        let y = (self.norm_y.clamp(0.0, 1.0) * (height as f32)).round() as i32;
        (x, y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameState {
    LeagueHub,
    Simulating,
    SimReady,
    PostMatchAction,
    CupResultAction,
    ContractRenewal,
    LevelUpPopup,
    NoticePopup,
    Unknown,
}

impl GameState {
    pub fn label_th(&self) -> &'static str {
        match self {
            GameState::LeagueHub => "หน้าหลักลีก (พร้อมจำลองแข่ง)",
            GameState::Simulating => "กำลังจำลองการแข่งขัน...",
            GameState::SimReady => "จำลองเสร็จแล้ว (รอเปิดผลแข่ง)",
            GameState::PostMatchAction => "หน้าหลังจบแมตช์ (ต่อไป / สุ่มรางวัล)",
            GameState::CupResultAction => "หน้าสรุปผลรายการชิงถ้วย (ต่อไป / ยอมรับ / จบ)",
            GameState::ContractRenewal => "หน้าต่างต่อสัญญาสตาฟ/นักเตะ",
            GameState::LevelUpPopup => "ผู้จัดการเลเวลเพิ่มขึ้น (ยอมรับ)",
            GameState::NoticePopup => "หน้าต่างยืนยัน (ยอมรับ)",
            GameState::Unknown => "ไม่รู้จักหน้าจอนี้",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectionResult {
    pub state: GameState,
    pub click_target: Option<ClickTarget>,
}

#[derive(Clone, Copy)]
struct NormRect {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

const LEAGUE_PLAY_YELLOW_ROI: NormRect = NormRect {
    x0: 0.695,
    y0: 0.872,
    x1: 0.829,
    y1: 0.915,
};
const LEAGUE_SIM_WHITE_ROI: NormRect = NormRect {
    x0: 0.580,
    y0: 0.872,
    x1: 0.692,
    y1: 0.915,
};
const LEAGUE_ABOVE_GUARD_ROI: NormRect = NormRect {
    x0: 0.580,
    y0: 0.800,
    x1: 0.829,
    y1: 0.840,
};
const LEAGUE_SIM_TARGET: ClickTarget = ClickTarget {
    norm_x: 0.636,
    norm_y: 0.894,
};

const POST_MATCH_CORE_ROI: NormRect = NormRect {
    x0: 0.745,
    y0: 0.945,
    x1: 0.830,
    y1: 0.988,
};
const POST_MATCH_ABOVE_GUARD_ROI: NormRect = NormRect {
    x0: 0.745,
    y0: 0.900,
    x1: 0.830,
    y1: 0.925,
};
const POST_MATCH_CENTROID_ROI: NormRect = NormRect {
    x0: 0.735,
    y0: 0.935,
    x1: 0.855,
    y1: 0.996,
};

const SIM_READY_TRIANGLE_ROI: NormRect = NormRect {
    x0: 0.831,
    y0: 0.949,
    x1: 0.851,
    y1: 0.971,
};
const SIM_READY_LEFT_GUARD_ROI: NormRect = NormRect {
    x0: 0.745,
    y0: 0.945,
    x1: 0.825,
    y1: 0.985,
};
const SIM_READY_TARGET: ClickTarget = ClickTarget {
    norm_x: 0.841,
    norm_y: 0.960,
};

const SIM_FOOTER_DARK_ROI: NormRect = NormRect {
    x0: 0.250,
    y0: 0.935,
    x1: 0.750,
    y1: 0.990,
};
const SIM_GOLD_DIVIDER_ROI: NormRect = NormRect {
    x0: 0.250,
    y0: 0.920,
    x1: 0.750,
    y1: 0.934,
};

#[derive(Clone, Copy)]
struct ContractModalLayout {
    renew_yellow_roi: NormRect,
    cancel_white_roi: NormRect,
    above_guard_roi: NormRect,
    renew_target: ClickTarget,
}

const CONTRACT_MODAL_LAYOUTS: &[ContractModalLayout] = &[
    // Staff contract renewal modal (auto14, "ต่อสัญญาสตาฟ")
    ContractModalLayout {
        renew_yellow_roi: NormRect {
            x0: 0.504,
            y0: 0.783,
            x1: 0.566,
            y1: 0.813,
        },
        cancel_white_roi: NormRect {
            x0: 0.434,
            y0: 0.783,
            x1: 0.496,
            y1: 0.813,
        },
        above_guard_roi: NormRect {
            x0: 0.434,
            y0: 0.730,
            x1: 0.566,
            y1: 0.765,
        },
        renew_target: ClickTarget {
            norm_x: 0.535,
            norm_y: 0.798,
        },
    },
    // Player contract renewal modal (auto18, "ต่อสัญญา")
    ContractModalLayout {
        renew_yellow_roi: NormRect {
            x0: 0.504,
            y0: 0.896,
            x1: 0.566,
            y1: 0.926,
        },
        cancel_white_roi: NormRect {
            x0: 0.434,
            y0: 0.896,
            x1: 0.496,
            y1: 0.926,
        },
        above_guard_roi: NormRect {
            x0: 0.434,
            y0: 0.840,
            x1: 0.566,
            y1: 0.875,
        },
        renew_target: ClickTarget {
            norm_x: 0.535,
            norm_y: 0.911,
        },
    },
];

const LEVEL_UP_BALL_YELLOW_ROI: NormRect = NormRect {
    x0: 0.461,
    y0: 0.280,
    x1: 0.535,
    y1: 0.411,
};
const LEVEL_UP_ACCEPT_WHITE_ROI: NormRect = NormRect {
    x0: 0.472,
    y0: 0.789,
    x1: 0.527,
    y1: 0.817,
};
const LEVEL_UP_LEFT_DARK_ROI: NormRect = NormRect {
    x0: 0.360,
    y0: 0.785,
    x1: 0.450,
    y1: 0.820,
};
const LEVEL_UP_RIGHT_DARK_ROI: NormRect = NormRect {
    x0: 0.550,
    y0: 0.785,
    x1: 0.640,
    y1: 0.820,
};
const LEVEL_UP_ACCEPT_TARGET: ClickTarget = ClickTarget {
    norm_x: 0.500,
    norm_y: 0.803,
};

const NOTICE_TOP_GOLD_ROI: NormRect = NormRect {
    x0: 0.400,
    y0: 0.366,
    x1: 0.600,
    y1: 0.376,
};
const NOTICE_ACCEPT_WHITE_ROI: NormRect = NormRect {
    x0: 0.474,
    y0: 0.567,
    x1: 0.525,
    y1: 0.590,
};
const NOTICE_LEFT_DARK_ROI: NormRect = NormRect {
    x0: 0.395,
    y0: 0.555,
    x1: 0.460,
    y1: 0.605,
};
const NOTICE_RIGHT_DARK_ROI: NormRect = NormRect {
    x0: 0.540,
    y0: 0.555,
    x1: 0.605,
    y1: 0.605,
};
const NOTICE_ABOVE_DARK_ROI: NormRect = NormRect {
    x0: 0.400,
    y0: 0.525,
    x1: 0.600,
    y1: 0.555,
};
const NOTICE_ACCEPT_TARGET: ClickTarget = ClickTarget {
    norm_x: 0.500,
    norm_y: 0.579,
};

const CUP_ACTION_LEFT_CORE_ROI: NormRect = NormRect {
    x0: 0.818,
    y0: 0.942,
    x1: 0.831,
    y1: 0.968,
};
const CUP_ACTION_BOX_ROI: NormRect = NormRect {
    x0: 0.816,
    y0: 0.937,
    x1: 0.839,
    y1: 0.974,
};
const CUP_ACTION_CENTROID_ROI: NormRect = NormRect {
    x0: 0.814,
    y0: 0.934,
    x1: 0.842,
    y1: 0.978,
};
const CUP_ACTION_LEFT_GUARD_ROI: NormRect = NormRect {
    x0: 0.745,
    y0: 0.935,
    x1: 0.805,
    y1: 0.985,
};
const CUP_ACTION_ABOVE_GUARD_ROI: NormRect = NormRect {
    x0: 0.810,
    y0: 0.880,
    x1: 0.845,
    y1: 0.920,
};
const CUP_ACTION_RIGHT_GUARD_ROI: NormRect = NormRect {
    x0: 0.850,
    y0: 0.935,
    x1: 0.890,
    y1: 0.980,
};

fn is_bright_yellow([r, g, b, _]: [u8; 4]) -> bool {
    r >= 180 && g >= 145 && b <= 95 && (r as i32 - b as i32) >= 100
}

fn is_subtle_gold([r, g, b, _]: [u8; 4]) -> bool {
    r >= 85 && g >= 65 && b <= 75 && (r as i32 - b as i32) >= 25 && (g as i32 - b as i32) >= 15
}

fn is_white_or_light_gray([r, g, b, _]: [u8; 4]) -> bool {
    r >= 170 && g >= 170 && b >= 170 && r.abs_diff(g) <= 25 && g.abs_diff(b) <= 25
}

fn is_dark([r, g, b, _]: [u8; 4]) -> bool {
    r <= 75 && g <= 75 && b <= 75
}

fn rect_bounds(frame: &RgbaFrame, rect: NormRect) -> (u32, u32, u32, u32) {
    let x0 = ((rect.x0 * frame.width as f32).floor() as u32).min(frame.width.saturating_sub(1));
    let y0 = ((rect.y0 * frame.height as f32).floor() as u32).min(frame.height.saturating_sub(1));
    let x1 = ((rect.x1 * frame.width as f32).ceil() as u32).clamp(x0 + 1, frame.width);
    let y1 = ((rect.y1 * frame.height as f32).ceil() as u32).clamp(y0 + 1, frame.height);
    (x0, y0, x1, y1)
}

fn roi_ratio<F: Fn([u8; 4]) -> bool>(frame: &RgbaFrame, rect: NormRect, step: u32, pred: F) -> f32 {
    let (x0, y0, x1, y1) = rect_bounds(frame, rect);
    let step = step.max(1);
    let mut matched = 0u64;
    let mut total = 0u64;
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            if pred(frame.pixel(x, y)) {
                matched += 1;
            }
            total += 1;
            x += step;
        }
        y += step;
    }
    if total == 0 {
        0.0
    } else {
        matched as f32 / total as f32
    }
}

fn roi_centroid<F: Fn([u8; 4]) -> bool>(
    frame: &RgbaFrame,
    rect: NormRect,
    step: u32,
    pred: F,
) -> Option<(f32, f32)> {
    let (x0, y0, x1, y1) = rect_bounds(frame, rect);
    let step = step.max(1);
    let mut sum_x = 0u64;
    let mut sum_y = 0u64;
    let mut count = 0u64;
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            if pred(frame.pixel(x, y)) {
                sum_x += x as u64;
                sum_y += y as u64;
                count += 1;
            }
            x += step;
        }
        y += step;
    }
    if count == 0 {
        return None;
    }
    let cx = (sum_x as f32 / count as f32) / frame.width as f32;
    let cy = (sum_y as f32 / count as f32) / frame.height as f32;
    Some((cx, cy))
}

pub fn classify_frame(frame: &RgbaFrame) -> DetectionResult {
    if !frame.is_valid() || frame.is_all_black() {
        return DetectionResult {
            state: GameState::Unknown,
            click_target: None,
        };
    }

    // 0. Contract Renewal modal popups (staff: auto14, player: auto18): white "ยกเลิก" + yellow "ต่อสัญญา" centered at bottom of modal.
    for layout in CONTRACT_MODAL_LAYOUTS {
        let contract_yellow = roi_ratio(frame, layout.renew_yellow_roi, 2, is_bright_yellow);
        let contract_white = roi_ratio(frame, layout.cancel_white_roi, 2, is_white_or_light_gray);
        let contract_above_yellow = roi_ratio(frame, layout.above_guard_roi, 3, is_bright_yellow);
        if contract_yellow >= 0.45 && contract_white >= 0.45 && contract_above_yellow <= 0.10 {
            return DetectionResult {
                state: GameState::ContractRenewal,
                click_target: Some(layout.renew_target),
            };
        }
    }

    // 0b. Manager Level Up modal popup ("ผู้จัดการเลเวลเพิ่มขึ้น"): golden ball + centered white "ยอมรับ" flanked by dark modal body.
    let level_up_ball = roi_ratio(frame, LEVEL_UP_BALL_YELLOW_ROI, 2, is_bright_yellow);
    let level_up_btn = roi_ratio(frame, LEVEL_UP_ACCEPT_WHITE_ROI, 2, is_white_or_light_gray);
    let level_up_left = roi_ratio(frame, LEVEL_UP_LEFT_DARK_ROI, 3, is_dark);
    let level_up_right = roi_ratio(frame, LEVEL_UP_RIGHT_DARK_ROI, 3, is_dark);
    if level_up_ball >= 0.25
        && level_up_btn >= 0.55
        && level_up_left >= 0.70
        && level_up_right >= 0.70
    {
        return DetectionResult {
            state: GameState::LevelUpPopup,
            click_target: Some(LEVEL_UP_ACCEPT_TARGET),
        };
    }

    // 0c. Confirmation / Notice modal popup (e.g. "ต่อสัญญาเสร็จเรียบร้อย", auto19):
    // thin gold top border + dark modal body + centered white "ยอมรับ" button.
    let notice_top_gold = roi_ratio(frame, NOTICE_TOP_GOLD_ROI, 1, is_subtle_gold);
    let notice_btn = roi_ratio(frame, NOTICE_ACCEPT_WHITE_ROI, 2, is_white_or_light_gray);
    let notice_left = roi_ratio(frame, NOTICE_LEFT_DARK_ROI, 3, is_dark);
    let notice_right = roi_ratio(frame, NOTICE_RIGHT_DARK_ROI, 3, is_dark);
    let notice_above = roi_ratio(frame, NOTICE_ABOVE_DARK_ROI, 3, is_dark);
    if notice_top_gold >= 0.06
        && notice_btn >= 0.55
        && notice_left >= 0.70
        && notice_right >= 0.70
        && notice_above >= 0.70
    {
        return DetectionResult {
            state: GameState::NoticePopup,
            click_target: Some(NOTICE_ACCEPT_TARGET),
        };
    }

    // 1. League Hub: yellow "แข่งขัน/เริ่มเกม" button + white "จำลองแข่ง" button + non-yellow above.
    let play_yellow = roi_ratio(frame, LEAGUE_PLAY_YELLOW_ROI, 2, is_bright_yellow);
    let sim_white = roi_ratio(frame, LEAGUE_SIM_WHITE_ROI, 2, is_white_or_light_gray);
    let above_yellow = roi_ratio(frame, LEAGUE_ABOVE_GUARD_ROI, 3, is_bright_yellow);
    if play_yellow >= 0.45 && sim_white >= 0.35 && above_yellow <= 0.10 {
        return DetectionResult {
            state: GameState::LeagueHub,
            click_target: Some(LEAGUE_SIM_TARGET),
        };
    }

    // 2. Post-Match / Ultimate Cup Action: wide yellow button ("ต่อไป" / "สุ่มเลือก") with non-yellow margin above.
    let post_yellow = roi_ratio(frame, POST_MATCH_CORE_ROI, 2, is_bright_yellow);
    let post_above_yellow = roi_ratio(frame, POST_MATCH_ABOVE_GUARD_ROI, 3, is_bright_yellow);
    if post_yellow >= 0.35 && post_above_yellow <= 0.10 {
        if let Some((cx, cy)) = roi_centroid(frame, POST_MATCH_CENTROID_ROI, 2, is_bright_yellow) {
            return DetectionResult {
                state: GameState::PostMatchAction,
                click_target: Some(ClickTarget {
                    norm_x: cx,
                    norm_y: cy,
                }),
            };
        }
    }

    // 2b. Ultimate Cup Summary / Results (auto11-13, auto15-16): compact yellow triangle ("ต่อไป") or check circle ("ยอมรับ"/"จบ").
    let cup_left_core = roi_ratio(frame, CUP_ACTION_LEFT_CORE_ROI, 1, is_bright_yellow);
    let cup_box_yellow = roi_ratio(frame, CUP_ACTION_BOX_ROI, 2, is_bright_yellow);
    let cup_left_guard = roi_ratio(frame, CUP_ACTION_LEFT_GUARD_ROI, 2, is_bright_yellow);
    let cup_above_guard = roi_ratio(frame, CUP_ACTION_ABOVE_GUARD_ROI, 3, is_bright_yellow);
    let cup_right_guard = roi_ratio(frame, CUP_ACTION_RIGHT_GUARD_ROI, 3, is_bright_yellow);
    if cup_left_core >= 0.35
        && cup_box_yellow >= 0.25
        && cup_left_guard <= 0.05
        && cup_above_guard <= 0.10
        && cup_right_guard <= 0.05
    {
        if let Some((cx, cy)) = roi_centroid(frame, CUP_ACTION_CENTROID_ROI, 1, is_bright_yellow) {
            return DetectionResult {
                state: GameState::CupResultAction,
                click_target: Some(ClickTarget {
                    norm_x: cx,
                    norm_y: cy,
                }),
            };
        }
    }

    // 3. Sim Ready: bright yellow "ผลแข่ง" triangle at bottom-right + dark footer bar.
    let footer_dark = roi_ratio(frame, SIM_FOOTER_DARK_ROI, 4, is_dark);
    let ready_triangle_yellow = roi_ratio(frame, SIM_READY_TRIANGLE_ROI, 1, is_bright_yellow);
    let ready_left_yellow = roi_ratio(frame, SIM_READY_LEFT_GUARD_ROI, 2, is_bright_yellow);
    if footer_dark >= 0.65 && ready_triangle_yellow >= 0.15 && ready_left_yellow <= 0.05 {
        return DetectionResult {
            state: GameState::SimReady,
            click_target: Some(SIM_READY_TARGET),
        };
    }

    // 4. Simulating: dark footer bar + subtle gold horizontal divider line, no bottom-right yellow button.
    let bottom_right_yellow = roi_ratio(frame, POST_MATCH_CENTROID_ROI, 2, is_bright_yellow);
    let gold_divider = roi_ratio(frame, SIM_GOLD_DIVIDER_ROI, 1, is_subtle_gold);
    if footer_dark >= 0.65 && bottom_right_yellow <= 0.02 && gold_divider >= 0.04 {
        return DetectionResult {
            state: GameState::Simulating,
            click_target: None,
        };
    }

    DetectionResult {
        state: GameState::Unknown,
        click_target: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn load_client_screenshot(filename: &str) -> RgbaFrame {
        let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        path.push("screenshots");
        path.push(filename);
        let img = image::open(&path)
            .unwrap_or_else(|e| panic!("failed to open {}: {e}", path.display()))
            .to_rgba8();
        let full = RgbaFrame::new(img.width(), img.height(), img.into_raw());
        full.crop(
            1,
            26,
            full.width.saturating_sub(2),
            full.height.saturating_sub(27),
        )
    }

    #[test]
    fn classifies_auto1_and_auto2_as_league_hub_with_simulate_button_target() {
        for file in ["auto1.png", "auto2.png"] {
            let frame = load_client_screenshot(file);
            let res = classify_frame(&frame);
            assert_eq!(res.state, GameState::LeagueHub, "file {file}");
            let target = res.click_target.expect("LeagueHub should have click target");
            let (cx, cy) = target.to_client_coords(1920, 1080);
            assert!(
                (1120..=1320).contains(&cx) && (945..=985).contains(&cy),
                "{file}: expected click inside จำลองแข่ง button, got ({cx}, {cy})"
            );
        }
    }

    #[test]
    fn classifies_auto3_and_auto4_as_simulating_with_no_click_target() {
        for file in ["auto3.png", "auto4.png"] {
            let frame = load_client_screenshot(file);
            let res = classify_frame(&frame);
            assert_eq!(res.state, GameState::Simulating, "file {file}");
            assert!(res.click_target.is_none(), "{file} should not click while simulating");
        }
    }

    #[test]
    fn classifies_auto5_as_sim_ready_with_result_triangle_target() {
        let frame = load_client_screenshot("auto5.png");
        let res = classify_frame(&frame);
        assert_eq!(res.state, GameState::SimReady);
        let target = res.click_target.expect("SimReady should have click target");
        let (cx, cy) = target.to_client_coords(1920, 1080);
        assert!(
            (1597..=1633).contains(&cx) && (1026..=1048).contains(&cy),
            "expected click inside ผลแข่ง triangle, got ({cx}, {cy})"
        );
    }

    #[test]
    fn classifies_auto6_to_auto10_as_post_match_action_with_button_centroid() {
        let cases: &[(&str, (i32, i32), (i32, i32))] = &[
            ("auto6.png", (1435, 1629), (1027, 1073)),
            ("auto7.png", (1435, 1629), (1027, 1073)),
            ("auto8.png", (1435, 1629), (1027, 1073)),
            ("auto9.png", (1417, 1611), (1027, 1073)),
            ("auto10.png", (1419, 1613), (1016, 1062)),
        ];

        for &(file, (min_x, max_x), (min_y, max_y)) in cases {
            let frame = load_client_screenshot(file);
            let res = classify_frame(&frame);
            assert_eq!(res.state, GameState::PostMatchAction, "file {file}");
            let target = res.click_target.expect("PostMatchAction should have click target");
            let (cx, cy) = target.to_client_coords(1920, 1080);
            assert!(
                (min_x..=max_x).contains(&cx) && (min_y..=max_y).contains(&cy),
                "{file}: expected click inside ({min_x}..={max_x}, {min_y}..={max_y}), got ({cx}, {cy})"
            );
        }
    }

    #[test]
    fn classifies_black_empty_and_solid_yellow_frames_as_unknown() {
        let zero = RgbaFrame::new(0, 0, vec![]);
        assert!(!zero.is_valid());
        assert_eq!(classify_frame(&zero).state, GameState::Unknown);

        let truncated = RgbaFrame::new(100, 100, vec![255; 12]);
        assert!(!truncated.is_valid());
        assert_eq!(classify_frame(&truncated).state, GameState::Unknown);

        let black = RgbaFrame::new(320, 180, vec![0; 320 * 180 * 4]);
        assert!(black.is_all_black());
        let black_res = classify_frame(&black);
        assert_eq!(black_res.state, GameState::Unknown);
        assert!(black_res.click_target.is_none());

        let mut yellow_data = Vec::with_capacity(320 * 180 * 4);
        for _ in 0..(320 * 180) {
            yellow_data.extend_from_slice(&[240, 210, 20, 255]);
        }
        let solid_yellow = RgbaFrame::new(320, 180, yellow_data);
        let yellow_res = classify_frame(&solid_yellow);
        assert_eq!(yellow_res.state, GameState::Unknown);
        assert!(yellow_res.click_target.is_none());

        let mut dark_gray_data = Vec::with_capacity(320 * 180 * 4);
        for _ in 0..(320 * 180) {
            dark_gray_data.extend_from_slice(&[30, 30, 30, 255]);
        }
        let dark_gray = RgbaFrame::new(320, 180, dark_gray_data);
        assert!(!dark_gray.is_all_black());
        assert_eq!(classify_frame(&dark_gray).state, GameState::Unknown);

        assert!(!GameState::LeagueHub.label_th().is_empty());
        assert!(!GameState::Unknown.label_th().is_empty());
    }

    #[test]
    fn is_all_black_detects_non_black_pixel_between_grid_points() {
        let mut frame = RgbaFrame::new(320, 180, vec![0; 320 * 180 * 4]);
        // Pixel (5, 5) lies between the old 10x10 sampling grid points.
        let idx = ((5 * 320 + 5) * 4) as usize;
        frame.data[idx..idx + 4].copy_from_slice(&[200, 200, 200, 255]);
        assert!(
            !frame.is_all_black(),
            "single bright pixel must not be treated as an all-black frame"
        );
    }

    #[test]
    fn classifies_auto11_to_auto13_auto15_auto16_as_cup_result_action() {
        for file in [
            "auto11.png",
            "auto12.png",
            "auto13.png",
            "auto15.png",
            "auto16.png",
        ] {
            let frame = load_client_screenshot(file);
            let res = classify_frame(&frame);
            assert_eq!(res.state, GameState::CupResultAction, "file {file}");
            let target = res
                .click_target
                .expect("CupResultAction should have click target");
            let (cx, cy) = target.to_client_coords(1920, 1080);
            assert!(
                (1568..=1610).contains(&cx) && (1012..=1052).contains(&cy),
                "{file}: expected click inside cup action icon, got ({cx}, {cy})"
            );
        }
    }

    #[test]
    fn classifies_auto14_as_contract_renewal_with_renew_button_target() {
        let frame = load_client_screenshot("auto14.png");
        let res = classify_frame(&frame);
        assert_eq!(res.state, GameState::ContractRenewal);
        let target = res
            .click_target
            .expect("ContractRenewal should have renew button target");
        let (cx, cy) = target.to_client_coords(1920, 1080);
        assert!(
            (968..=1086).contains(&cx) && (846..=878).contains(&cy),
            "expected click inside ต่อสัญญา button, got ({cx}, {cy})"
        );
    }

    #[test]
    fn classifies_auto18_as_player_contract_renewal_with_renew_button_target() {
        let frame = load_client_screenshot("auto18.png");
        assert_eq!((frame.width, frame.height), (1280, 720));
        let res = classify_frame(&frame);
        assert_eq!(res.state, GameState::ContractRenewal);
        let target = res
            .click_target
            .expect("ContractRenewal should have renew button target");
        let (cx, cy) = target.to_client_coords(frame.width, frame.height);
        assert!(
            (646..=722).contains(&cx) && (646..=666).contains(&cy),
            "expected click inside player ต่อสัญญา button, got ({cx}, {cy})"
        );
    }

    #[test]
    fn classifies_auto20_to_auto22_as_cup_result_action_at_720p() {
        for file in ["auto20.png", "auto21.png", "auto22.png"] {
            let frame = load_client_screenshot(file);
            assert_eq!((frame.width, frame.height), (1280, 720), "file {file}");
            let res = classify_frame(&frame);
            assert_eq!(res.state, GameState::CupResultAction, "file {file}");
            let target = res
                .click_target
                .expect("CupResultAction should have click target");
            let (cx, cy) = target.to_client_coords(frame.width, frame.height);
            assert!(
                (1046..=1073).contains(&cx) && (675..=701).contains(&cy),
                "{file}: expected click inside cup action icon, got ({cx}, {cy})"
            );
        }
    }

    #[test]
    fn classifies_auto19_as_notice_popup_with_accept_button_target() {
        let frame = load_client_screenshot("auto19.png");
        assert_eq!((frame.width, frame.height), (1280, 720));
        let res = classify_frame(&frame);
        assert_eq!(res.state, GameState::NoticePopup);
        let target = res
            .click_target
            .expect("NoticePopup should have accept button target");
        let (cx, cy) = target.to_client_coords(frame.width, frame.height);
        assert!(
            (604..=675).contains(&cx) && (407..=426).contains(&cy),
            "expected click inside ยอมรับ button, got ({cx}, {cy})"
        );
    }

    #[test]
    fn classifies_auto17_as_level_up_popup_with_accept_button_target() {
        let frame = load_client_screenshot("auto17.png");
        let res = classify_frame(&frame);
        assert_eq!(res.state, GameState::LevelUpPopup);
        let target = res
            .click_target
            .expect("LevelUpPopup should have accept button target");
        let (cx, cy) = target.to_client_coords(1920, 1080);
        assert!(
            (906..=1012).contains(&cx) && (852..=882).contains(&cy),
            "expected click inside ยอมรับ button, got ({cx}, {cy})"
        );
    }
}
