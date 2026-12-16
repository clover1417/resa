use anyhow::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use resvg::{
    tiny_skia::{Color, IntRect, Pixmap, PixmapPaint, Transform},
    usvg,
};
use std::{env, fmt::Write};

const WORD: &[u8] = include_bytes!("../../../../assets/resa/word-dark.svg");
const BG: [u8; 3] = [19, 21, 40];

#[derive(PartialEq, Eq)]
enum Protocol {
    Kitty,
    Cells,
}

fn protocol() -> Protocol {
    let term = env::var("TERM").unwrap_or_default();
    if env::var_os("TMUX").is_some()
        || env::var_os("STY").is_some()
        || term.starts_with("screen")
        || env::var_os("RESA_NO_IMAGES").is_some()
    {
        return Protocol::Cells;
    }
    if env::var("KONSOLE_VERSION")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or_default()
        >= 240000
        || term == "xterm-kitty"
        || matches!(
            env::var("TERM_PROGRAM").as_deref(),
            Ok("WezTerm" | "ghostty" | "kitty")
        )
    {
        Protocol::Kitty
    } else {
        Protocol::Cells
    }
}

fn word(width: u32, height: u32) -> Result<Pixmap> {
    let tree = usvg::Tree::from_data(WORD, &usvg::Options::default())?;
    let mut pix = Pixmap::new(width, height).unwrap();
    pix.fill(Color::from_rgba8(BG[0], BG[1], BG[2], 255));
    let scale = Transform::from_scale(
        width as f32 / tree.size().width(),
        height as f32 / tree.size().height(),
    );
    resvg::render(&tree, scale, &mut pix.as_mut());
    Ok(pix)
}

// Both terminal views use the same desktop layers. Only the bottom strip moves.
pub struct Banner {
    protocol: Protocol,
    skyline: Pixmap,
    rails: Pixmap,
    train: Pixmap,
    mark: Pixmap,
    id: u32,
    previous: Option<(usize, bool, usize)>,
}

impl Banner {
    pub fn new() -> Result<Self> {
        let skyline = Pixmap::decode_png(include_bytes!("../../../art/dusk.png"))?;
        let rails = skyline
            .clone_rect(IntRect::from_xywh(0, 115, 640, 29).unwrap())
            .unwrap();
        let train = Pixmap::decode_png(include_bytes!("../../../art/train.png"))?;
        Ok(Self {
            protocol: protocol(),
            skyline,
            rails,
            train,
            mark: word(26, 8)?,
            id: std::process::id() * 4,
            previous: None,
        })
    }

    fn train_strip(&self, on: bool, frame: usize) -> Pixmap {
        let mut rail = self.rails.clone();
        let x = if on {
            ((frame * 6 + 494) % 820) as i32 - 180
        } else {
            314
        };
        let paint = PixmapPaint {
            opacity: if on {
                1.
            } else {
                0.35 + 0.08 * (frame as f32 * 0.16).sin()
            },
            ..Default::default()
        };
        rail.draw_pixmap(
            x,
            1,
            self.train.as_ref(),
            &paint,
            Transform::identity(),
            None,
        );
        rail
    }

    pub fn paint(
        &mut self,
        buf: &mut String,
        width: usize,
        on: bool,
        frame: usize,
        reset: bool,
    ) -> Result<()> {
        let frame = if on { frame } else { frame / 4 * 4 };
        let key = (width, on, frame);
        if !reset && self.previous == Some(key) {
            return Ok(());
        }
        let refresh = reset
            || self
                .previous
                .is_none_or(|(w, running, _)| width != w || on != running);
        self.previous = Some(key);
        let mut strip = self.train_strip(on, frame);
        if self.protocol == Protocol::Cells {
            if refresh {
                cells(buf, &self.mark, 3, 2, 26, 4);
            }
            let cols = (width - 31).min(65);
            let mut wide = self.skyline.clone();
            wide.draw_pixmap(
                0,
                115,
                strip.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
            shade(&mut wide, on);
            cells(buf, &wide, width - cols + 1, 1, cols, 5);
        } else {
            let cols = (width - 27).min(62);
            let col = width - cols + 1;
            if reset {
                transmit(buf, self.id, 2, 4, 3, 20, &word(273, 84)?)?;
            }
            if refresh {
                let mut sky = self
                    .skyline
                    .clone_rect(IntRect::from_xywh(0, 0, 640, 115).unwrap())
                    .unwrap();
                shade(&mut sky, on);
                transmit(buf, self.id + 1, 1, col, 4, cols, &sky)?;
            }
            shade(&mut strip, on);
            transmit(buf, self.id + 2, 5, col, 1, cols, &strip)?;
        }
        Ok(())
    }
}

fn shade(image: &mut Pixmap, on: bool) {
    for (i, px) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let t = ((i % 640) as f32 / 240.).min(1.);
        let gain = t * t * (3. - 2. * t) * if on { 1. } else { 0.67 };
        for k in 0..3 {
            px[k] = (BG[k] as f32 + (px[k] as f32 - BG[k] as f32) * gain) as u8;
        }
    }
}

fn transmit(
    buf: &mut String,
    id: u32,
    row: usize,
    col: usize,
    rows: usize,
    cols: usize,
    pix: &Pixmap,
) -> Result<()> {
    let data = STANDARD.encode(pix.encode_png()?);
    write!(buf, "\x1b[{row};{col}H\x1b_Ga=d,d=I,i={id},q=2\x1b\\")?;
    let mut chunks = data.as_bytes().chunks(4096).peekable();
    let mut start = true;
    while let Some(part) = chunks.next() {
        buf.push_str("\x1b_G");
        if start {
            write!(buf, "a=T,f=100,i={id},c={cols},r={rows},C=1,")?;
            start = false;
        }
        write!(
            buf,
            "q=2,m={};{}\x1b\\",
            usize::from(chunks.peek().is_some()),
            std::str::from_utf8(part)?
        )?;
    }
    Ok(())
}

fn cells(buf: &mut String, pix: &Pixmap, col: usize, row: usize, cols: usize, rows: usize) {
    for y in 0..rows {
        let _ = write!(buf, "\x1b[{};{col}H", row + y);
        for x in 0..cols {
            let sample = |dy| {
                let u = (x * 2 + 1) * pix.width() as usize / (2 * cols);
                let v = (4 * y + dy) * pix.height() as usize / (4 * rows);
                pix.pixel(u as u32, v as u32).unwrap()
            };
            let (a, b) = (sample(1), sample(3));
            let _ = write!(
                buf,
                "\x1b[38;2;{};{};{};48;2;{};{};{}m▀",
                a.red(),
                a.green(),
                a.blue(),
                b.red(),
                b.green(),
                b.blue()
            );
        }
    }
}
