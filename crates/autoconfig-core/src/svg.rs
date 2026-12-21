use serde::Serialize;
use std::f64::consts::PI;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PathOp {
    MoveTo {
        x: f32,
        y: f32,
    },
    LineTo {
        x: f32,
        y: f32,
    },
    CubicTo {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x: f32,
        y: f32,
    },
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvgError {
    InvalidViewBox,
    InvalidPath,
}

impl std::fmt::Display for SvgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidViewBox => write!(f, "invalid SVG viewBox"),
            Self::InvalidPath => write!(f, "invalid SVG path data"),
        }
    }
}

impl std::error::Error for SvgError {}

#[derive(Clone, Copy)]
struct ViewBox {
    min_x: f64,
    min_y: f64,
    width: f64,
    height: f64,
}

impl ViewBox {
    fn parse(s: &str) -> Result<Self, SvgError> {
        let vals: Vec<f64> = s
            .split(|c: char| c.is_ascii_whitespace() || c == ',')
            .filter(|t| !t.is_empty())
            .map(|t| t.parse::<f64>().map_err(|_| SvgError::InvalidViewBox))
            .collect::<Result<_, _>>()?;
        if vals.len() != 4 || !vals.iter().all(|v| v.is_finite()) {
            return Err(SvgError::InvalidViewBox);
        }
        if vals[2] <= 0.0 || vals[3] <= 0.0 {
            return Err(SvgError::InvalidViewBox);
        }
        Ok(Self {
            min_x: vals[0],
            min_y: vals[1],
            width: vals[2],
            height: vals[3],
        })
    }

    fn map(&self, x: f64, y: f64) -> (f32, f32) {
        let span = self.width.max(self.height);
        let pad_x = (span - self.width) * 0.5;
        let pad_y = (span - self.height) * 0.5;
        (
            ((x - self.min_x + pad_x) / span) as f32,
            ((y - self.min_y + pad_y) / span) as f32,
        )
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws_comma(&mut self) {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_whitespace() || b == b',' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn next_cmd(&mut self) -> Option<u8> {
        self.skip_ws_comma();
        let &b = self.bytes.get(self.pos)?;
        if b.is_ascii_alphabetic() {
            self.pos += 1;
            Some(b)
        } else {
            None
        }
    }

    fn has_number(&mut self) -> bool {
        self.skip_ws_comma();
        matches!(
            self.bytes.get(self.pos),
            Some(b'0'..=b'9' | b'+' | b'-' | b'.')
        )
    }

    fn next_number(&mut self) -> Result<f64, SvgError> {
        self.skip_ws_comma();
        let start = self.pos;
        if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
            self.pos += 1;
        }
        let mut saw_digit = false;
        while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
            saw_digit = true;
            self.pos += 1;
        }
        if matches!(self.bytes.get(self.pos), Some(b'.')) {
            self.pos += 1;
            while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                saw_digit = true;
                self.pos += 1;
            }
        }
        if !saw_digit {
            return Err(SvgError::InvalidPath);
        }
        let slice =
            std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| SvgError::InvalidPath)?;
        let val = slice.parse::<f64>().map_err(|_| SvgError::InvalidPath)?;
        if !val.is_finite() {
            return Err(SvgError::InvalidPath);
        }
        Ok(val)
    }

    fn next_flag(&mut self) -> Result<bool, SvgError> {
        self.skip_ws_comma();
        match self.bytes.get(self.pos) {
            Some(b'0') => {
                self.pos += 1;
                Ok(false)
            }
            Some(b'1') => {
                self.pos += 1;
                Ok(true)
            }
            _ => Err(SvgError::InvalidPath),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_arc_as_cubics(
    ops: &mut Vec<PathOp>,
    vb: ViewBox,
    x1: f64,
    y1: f64,
    mut rx: f64,
    mut ry: f64,
    x_rot_deg: f64,
    large_arc: bool,
    sweep: bool,
    x2: f64,
    y2: f64,
) {
    if (x1 - x2).abs() < 1e-12 && (y1 - y2).abs() < 1e-12 {
        return;
    }
    rx = rx.abs();
    ry = ry.abs();
    if rx < 1e-12 || ry < 1e-12 {
        let (x, y) = vb.map(x2, y2);
        ops.push(PathOp::LineTo { x, y });
        return;
    }
    let phi = x_rot_deg.to_radians();
    let (sin_p, cos_p) = phi.sin_cos();
    let dx2 = (x1 - x2) * 0.5;
    let dy2 = (y1 - y2) * 0.5;
    let x1p = cos_p * dx2 + sin_p * dy2;
    let y1p = -sin_p * dx2 + cos_p * dy2;
    let (mut rx_sq, mut ry_sq) = (rx * rx, ry * ry);
    let lambda = (x1p * x1p) / rx_sq + (y1p * y1p) / ry_sq;
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
        rx_sq = rx * rx;
        ry_sq = ry * ry;
    }
    let num = (rx_sq * ry_sq - rx_sq * y1p * y1p - ry_sq * x1p * x1p).max(0.0);
    let den = (rx_sq * y1p * y1p + ry_sq * x1p * x1p).max(1e-24);
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-ry * x1p / rx);
    let cx = cos_p * cxp - sin_p * cyp + (x1 + x2) * 0.5;
    let cy = sin_p * cxp + cos_p * cyp + (y1 + y2) * 0.5;
    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| -> f64 {
        (ux * vy - uy * vx).atan2(ux * vx + uy * vy)
    };
    let (ux, uy) = ((x1p - cxp) / rx, (y1p - cyp) / ry);
    let (vx, vy) = ((-x1p - cxp) / rx, (-y1p - cyp) / ry);
    let theta1 = angle(1.0, 0.0, ux, uy);
    let mut dtheta = angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= 2.0 * PI;
    } else if sweep && dtheta < 0.0 {
        dtheta += 2.0 * PI;
    }
    let segs = ((dtheta.abs() / (PI * 0.5)).ceil() as usize).max(1);
    let seg_angle = dtheta / segs as f64;
    let alpha = (4.0 / 3.0) * (seg_angle * 0.25).tan();
    let to_xy = |t: f64| {
        let (st, ct) = t.sin_cos();
        let (px, py) = (rx * ct, ry * st);
        (cx + cos_p * px - sin_p * py, cy + sin_p * px + cos_p * py)
    };
    let to_d = |t: f64| {
        let (st, ct) = t.sin_cos();
        let (dx, dy) = (-rx * st, ry * ct);
        (cos_p * dx - sin_p * dy, sin_p * dx + cos_p * dy)
    };
    for i in 0..segs {
        let t0 = theta1 + i as f64 * seg_angle;
        let t1 = t0 + seg_angle;
        let (p0x, p0y) = to_xy(t0);
        let (d0x, d0y) = to_d(t0);
        let (p1x, p1y) = to_xy(t1);
        let (d1x, d1y) = to_d(t1);
        let (x1m, y1m) = vb.map(p0x + alpha * d0x, p0y + alpha * d0y);
        let (x2m, y2m) = vb.map(p1x - alpha * d1x, p1y - alpha * d1y);
        let (xm, ym) = vb.map(p1x, p1y);
        ops.push(PathOp::CubicTo {
            x1: x1m,
            y1: y1m,
            x2: x2m,
            y2: y2m,
            x: xm,
            y: ym,
        });
    }
}

pub fn compile_svg_path(d: &str, view_box: &str) -> Result<Vec<PathOp>, SvgError> {
    let vb = ViewBox::parse(view_box)?;
    let mut p = Parser::new(d);
    let mut ops = Vec::new();
    let (mut cx, mut cy) = (0.0f64, 0.0f64);
    let (mut sx, mut sy) = (0.0f64, 0.0f64);
    let mut active_cmd = 0u8;

    loop {
        if let Some(c) = p.next_cmd() {
            active_cmd = c;
        } else if !p.has_number() {
            break;
        } else if active_cmd == 0 {
            return Err(SvgError::InvalidPath);
        } else if active_cmd == b'M' {
            active_cmd = b'L';
        } else if active_cmd == b'm' {
            active_cmd = b'l';
        }

        let rel = active_cmd.is_ascii_lowercase();
        match active_cmd.to_ascii_uppercase() {
            b'M' => {
                let (mut x, mut y) = (p.next_number()?, p.next_number()?);
                if rel {
                    x += cx;
                    y += cy;
                }
                cx = x;
                cy = y;
                sx = x;
                sy = y;
                let (nx, ny) = vb.map(x, y);
                ops.push(PathOp::MoveTo { x: nx, y: ny });
                active_cmd = if rel { b'l' } else { b'L' };
            }
            b'L' => {
                let (mut x, mut y) = (p.next_number()?, p.next_number()?);
                if rel {
                    x += cx;
                    y += cy;
                }
                cx = x;
                cy = y;
                let (nx, ny) = vb.map(x, y);
                ops.push(PathOp::LineTo { x: nx, y: ny });
            }
            b'H' => {
                let mut x = p.next_number()?;
                if rel {
                    x += cx;
                }
                cx = x;
                let (nx, ny) = vb.map(cx, cy);
                ops.push(PathOp::LineTo { x: nx, y: ny });
            }
            b'V' => {
                let mut y = p.next_number()?;
                if rel {
                    y += cy;
                }
                cy = y;
                let (nx, ny) = vb.map(cx, cy);
                ops.push(PathOp::LineTo { x: nx, y: ny });
            }
            b'C' => {
                let (mut x1, mut y1) = (p.next_number()?, p.next_number()?);
                let (mut x2, mut y2) = (p.next_number()?, p.next_number()?);
                let (mut x, mut y) = (p.next_number()?, p.next_number()?);
                if rel {
                    x1 += cx;
                    y1 += cy;
                    x2 += cx;
                    y2 += cy;
                    x += cx;
                    y += cy;
                }
                cx = x;
                cy = y;
                let (x1m, y1m) = vb.map(x1, y1);
                let (x2m, y2m) = vb.map(x2, y2);
                let (xm, ym) = vb.map(x, y);
                ops.push(PathOp::CubicTo {
                    x1: x1m,
                    y1: y1m,
                    x2: x2m,
                    y2: y2m,
                    x: xm,
                    y: ym,
                });
            }
            b'A' => {
                let rx = p.next_number()?;
                let ry = p.next_number()?;
                let x_rot = p.next_number()?;
                let large_arc = p.next_flag()?;
                let sweep = p.next_flag()?;
                let (mut x, mut y) = (p.next_number()?, p.next_number()?);
                if rel {
                    x += cx;
                    y += cy;
                }
                push_arc_as_cubics(&mut ops, vb, cx, cy, rx, ry, x_rot, large_arc, sweep, x, y);
                cx = x;
                cy = y;
            }
            b'Z' => {
                ops.push(PathOp::Close);
                cx = sx;
                cy = sy;
                active_cmd = 0;
            }
            _ => return Err(SvgError::InvalidPath),
        }
    }
    Ok(ops)
}

pub fn ui_icon(name: &str) -> Option<(&'static str, &'static str)> {
    let pair = match name {
        "bolt" => ("M13 2L4 14h6l-1 8 9-12h-6l1-8z", "0 0 24 24"),
        "check" => (
            "M9 16.2L4.8 12l-1.4 1.4L9 19 21 7l-1.4-1.4L9 16.2z",
            "0 0 24 24",
        ),
        "undo" => (
            "M12.5 8c-2.65 0-5.05 1-6.9 2.6L2 7v9h9l-3.62-3.62c1.39-1.16 3.16-1.88 5.12-1.88 3.54 0 6.55 2.31 7.6 5.5l2.37-.78C21.08 11.03 17.15 8 12.5 8z",
            "0 0 24 24",
        ),
        "refresh" => (
            "M17.65 6.35A7.95 7.95 0 0 0 12 4a8 8 0 1 0 7.73 10h-2.08A6 6 0 1 1 12 6c1.66 0 3.14.69 4.22 1.78L13 11h7V4l-2.35 2.35z",
            "0 0 24 24",
        ),
        "gpu" => (
            "M4 6h16a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2zm1 3v6h14V9H5zm2 1.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zm5 0h5v3h-5v-3z",
            "0 0 24 24",
        ),
        "cpu" => (
            "M9 2h2v2h2V2h2v2h1a2 2 0 0 1 2 2v1h2v2h-2v2h2v2h-2v2h2v2h-2v1a2 2 0 0 1-2 2h-1v2h-2v-2h-2v2H9v-2H8a2 2 0 0 1-2-2v-1H4v-2h2v-2H4v-2h2V9H4V7h2V6a2 2 0 0 1 2-2h1V2zm-1 6v8h8V8H8z",
            "0 0 24 24",
        ),
        _ => return None,
    };
    Some(pair)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_all_builtin_ui_icons() {
        for name in ["bolt", "check", "undo", "refresh", "gpu", "cpu"] {
            let (d, vb) = ui_icon(name).expect(name);
            let ops = compile_svg_path(d, vb).expect(name);
            assert!(!ops.is_empty(), "{name} produced no ops");
        }
    }
}
