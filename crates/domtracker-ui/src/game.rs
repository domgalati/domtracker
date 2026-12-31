//! LOST SIGNAL, a small game hidden behind PROJECT > TIME STATS.
//!
//! You are a plug on a circuit board that is wired differently every level. Pick up the sixteen
//! steps, 0 to F, then get to the OUT jack. Taking steps in order is worth more. Noise roams the
//! wires: HISS drifts, HUM follows you, and a MUTE pulse silences whatever is close for a while.
//!
//! It runs on top of the tracker, so the song plays on and nothing in the project changes.

use crate::framebuffer::{Color, Framebuffer, Theme, FB_H, FB_W};
use crate::state::Button;

/// Pressing Edit this many times on TIME STATS opens the game, with no longer than this between presses.
pub(crate) const HAMMER_TAPS: u32 = 8;
pub(crate) const HAMMER_MS: u32 = 400;
/// Edit does nothing for this long after that, so leftover presses don't skip the rules.
const SETTLE_MS: u32 = 1000;

const COLS: usize = 13;
const ROWS: usize = 8;
const NODES: usize = COLS * ROWS;
const GAP: i32 = 24;
const X0: i32 = 16;
const Y0: i32 = 46;
/// The IN jack, where the plug starts, and the OUT jack.
const IN: usize = 4 * COLS;
const OUT: usize = 3 * COLS + COLS - 1;

const STEPS: usize = 16;
const PLUG_MS: u32 = 130;
const MUTE_MS: u32 = 4000;
const MUTE_RADIUS: i32 = 76;
const PULSE_MS: u32 = 300;
const READY_MS: u32 = 1200;
const MAX_MUTES: u32 = 3;
const TOUCH: i32 = 9;

const DIRS: [Button; 4] = [Button::Up, Button::Down, Button::Left, Button::Right];

fn opposite(d: Button) -> Button {
    match d {
        Button::Up => Button::Down,
        Button::Down => Button::Up,
        Button::Left => Button::Right,
        _ => Button::Left,
    }
}

/// The node next to `n`, wired or not.
fn beside(n: usize, d: Button) -> Option<usize> {
    let (col, row) = (n % COLS, n / COLS);
    match d {
        Button::Up => (row > 0).then(|| n - COLS),
        Button::Down => (row + 1 < ROWS).then(|| n + COLS),
        Button::Left => (col > 0).then(|| n - 1),
        Button::Right => (col + 1 < COLS).then(|| n + 1),
        _ => None,
    }
}

fn node_px(n: usize) -> (i32, i32) {
    (X0 + (n % COLS) as i32 * GAP, Y0 + (n / COLS) as i32 * GAP)
}

#[derive(Debug, Clone)]
struct Rng(u32);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as usize % n
    }
}

/// Which neighbours each node is wired to.
#[derive(Debug, Clone)]
struct Board {
    wires: [[bool; 4]; NODES],
}

impl Board {
    /// Every node can be reached, and none is a dead end to be trapped in.
    fn new(rng: &mut Rng) -> Self {
        let mut b = Board { wires: [[false; 4]; NODES] };
        let mut seen = [false; NODES];
        let mut trail = vec![IN];
        seen[IN] = true;
        while let Some(&n) = trail.last() {
            let fresh: Vec<Button> =
                DIRS.into_iter().filter(|&d| beside(n, d).is_some_and(|m| !seen[m])).collect();
            if fresh.is_empty() {
                trail.pop();
                continue;
            }
            let next = b.wire(n, fresh[rng.below(fresh.len())]);
            seen[next] = true;
            trail.push(next);
        }
        for n in 0..NODES {
            let spare: Vec<Button> =
                DIRS.into_iter().filter(|&d| beside(n, d).is_some() && b.next(n, d).is_none()).collect();
            if !spare.is_empty() && (b.exits(n).len() < 2 || rng.below(5) == 0) {
                b.wire(n, spare[rng.below(spare.len())]);
            }
        }
        b
    }

    fn wire(&mut self, n: usize, d: Button) -> usize {
        let m = beside(n, d).expect("wires stay on the board");
        self.wires[n][d as usize] = true;
        self.wires[m][opposite(d) as usize] = true;
        m
    }

    fn next(&self, n: usize, d: Button) -> Option<usize> {
        if self.wires[n][d as usize] { beside(n, d) } else { None }
    }

    fn exits(&self, n: usize) -> Vec<Button> {
        DIRS.into_iter().filter(|&d| self.next(n, d).is_some()).collect()
    }

    /// How many wires each node is from `to`.
    fn distances(&self, to: usize) -> [usize; NODES] {
        let mut dist = [usize::MAX; NODES];
        dist[to] = 0;
        let mut queue = std::collections::VecDeque::from([to]);
        while let Some(n) = queue.pop_front() {
            for d in self.exits(n) {
                let m = beside(n, d).expect("exits lead somewhere");
                if dist[m] == usize::MAX {
                    dist[m] = dist[n] + 1;
                    queue.push_back(m);
                }
            }
        }
        dist
    }
}

/// Something on the wires: at `node`, or `ms` of the way along to the next one.
#[derive(Debug, Clone, Copy)]
struct Mover {
    node: usize,
    going: Option<Button>,
    facing: Button,
    ms: u32,
    wire_ms: u32,
}

impl Mover {
    fn new(node: usize, facing: Button, wire_ms: u32) -> Self {
        Mover { node, going: None, facing, ms: 0, wire_ms }
    }

    fn go(&mut self, d: Button) {
        (self.going, self.facing, self.ms) = (Some(d), d, 0);
    }

    fn turn_back(&mut self) {
        let Some(d) = self.going else { return };
        self.node = beside(self.node, d).expect("moving along a wire");
        self.ms = self.wire_ms - self.ms;
        (self.going, self.facing) = (Some(opposite(d)), opposite(d));
    }

    /// Moves along, stopping at the next node.
    fn advance(&mut self, dt: u32) {
        let Some(d) = self.going else { return };
        self.ms += dt;
        if self.ms >= self.wire_ms {
            self.node = beside(self.node, d).expect("moving along a wire");
            (self.going, self.ms) = (None, 0);
        }
    }

    fn px(&self) -> (i32, i32) {
        let (x, y) = node_px(self.node);
        let along = (self.ms as i32 * GAP) / self.wire_ms as i32;
        match self.going {
            Some(Button::Up) => (x, y - along),
            Some(Button::Down) => (x, y + along),
            Some(Button::Left) => (x - along, y),
            Some(Button::Right) => (x + along, y),
            _ => (x, y),
        }
    }
}

fn near(a: (i32, i32), b: (i32, i32), r: i32) -> bool {
    let (dx, dy) = (a.0 - b.0, a.1 - b.1);
    dx * dx + dy * dy <= r * r
}

#[derive(Debug, Clone)]
struct Noise {
    at: Mover,
    /// HUM follows the plug, HISS drifts
    hum: bool,
    muted_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The rules, until Edit
    Intro,
    Ready(u32),
    Play,
    Over,
}

#[derive(Debug, Clone)]
pub struct Game {
    phase: Phase,
    rng: Rng,
    board: Board,
    /// Where each step is, until it is picked up
    steps: [Option<usize>; STEPS],
    last_step: Option<usize>,
    streak: u32,
    plug: Mover,
    noise: Vec<Noise>,
    /// Directions held, latest last, and one pressed since the plug last set off
    held: Vec<Button>,
    tapped: Option<Button>,
    mutes: u32,
    pulse: Option<((i32, i32), u32)>,
    lives: u32,
    level: u32,
    score: u32,
    best: u32,
    clock: u32,
}

impl Game {
    pub(crate) fn new(seed: u32, best: u32) -> Self {
        let mut rng = Rng(seed ^ 0x9E37_79B9);
        if rng.0 == 0 {
            rng.0 = 1;
        }
        let board = Board::new(&mut rng);
        let mut g = Game {
            phase: Phase::Intro,
            rng,
            board,
            steps: [None; STEPS],
            last_step: None,
            streak: 0,
            plug: Mover::new(IN, Button::Right, PLUG_MS),
            noise: Vec::new(),
            held: Vec::new(),
            tapped: None,
            mutes: 1,
            pulse: None,
            lives: 3,
            level: 1,
            score: 0,
            best,
            clock: 0,
        };
        g.lay_out();
        g
    }

    pub(crate) fn best(&self) -> u32 {
        self.best
    }

    fn lay_out(&mut self) {
        let mut free: Vec<usize> = (0..NODES).filter(|&n| n != IN && n != OUT).collect();
        for s in 0..STEPS {
            let i = self.rng.below(free.len());
            self.steps[s] = Some(free.swap_remove(i));
        }
        (self.last_step, self.streak) = (None, 0);
        self.reset_movers();
    }

    fn reset_movers(&mut self) {
        self.plug = Mover::new(IN, Button::Right, PLUG_MS);
        self.tapped = None;
        self.pulse = None;
        self.noise.clear();
        // Level 1 has two HISS and a HUM. Later ones are busier, then faster.
        let count = (2 + self.level as usize).min(6);
        for i in 0..count {
            let hum = i % 2 == 1;
            let slowest = if hum { 270 } else { 230 };
            let wire_ms = slowest - (self.level * 10).min(100);
            let node = (i * 3 % ROWS) * COLS + COLS - 2 - i % 3;
            self.noise.push(Noise { at: Mover::new(node, Button::Left, wire_ms), hum, muted_ms: 0 });
        }
    }

    pub(crate) fn button(&mut self, btn: Button, down: bool) {
        if DIRS.contains(&btn) {
            self.held.retain(|&d| d != btn);
            if down {
                self.held.push(btn);
                self.tapped = Some(btn);
            }
        } else if btn == Button::Edit && down {
            match self.phase {
                Phase::Intro if self.clock < SETTLE_MS => {}
                Phase::Intro => self.phase = Phase::Ready(READY_MS),
                Phase::Over => {
                    let held = std::mem::take(&mut self.held);
                    *self = Game::new(self.rng.0, self.best);
                    (self.held, self.phase) = (held, Phase::Ready(READY_MS));
                }
                Phase::Play => self.mute(),
                Phase::Ready(_) => {}
            }
        }
    }

    fn mute(&mut self) {
        if self.mutes == 0 {
            return;
        }
        self.mutes -= 1;
        let from = self.plug.px();
        self.pulse = Some((from, 0));
        for n in &mut self.noise {
            if near(from, n.at.px(), MUTE_RADIUS) {
                n.muted_ms = MUTE_MS;
            }
        }
    }

    pub(crate) fn tick(&mut self, dt_ms: u32) {
        self.clock = self.clock.wrapping_add(dt_ms);
        // In small steps, so a slow frame can't carry things through each other
        let mut left = dt_ms;
        while left > 0 {
            let dt = left.min(16);
            left -= dt;
            match self.phase {
                Phase::Ready(ms) if ms > dt => self.phase = Phase::Ready(ms - dt),
                Phase::Ready(_) => self.phase = Phase::Play,
                Phase::Play => self.play(dt),
                Phase::Intro | Phase::Over => return,
            }
        }
    }

    fn play(&mut self, dt: u32) {
        self.pulse = self.pulse.map(|(at, ms)| (at, ms + dt)).filter(|p| p.1 < PULSE_MS);
        self.steer();
        self.plug.advance(dt);
        if self.plug.going.is_none() {
            self.pick_up();
            if self.plug.node == OUT && self.open() {
                self.next_level();
                return;
            }
        }
        self.move_noise(dt);
        let plug = self.plug.px();
        if self.noise.iter().any(|n| n.muted_ms == 0 && near(plug, n.at.px(), TOUCH)) {
            self.lives -= 1;
            self.streak = 0;
            if self.lives == 0 {
                self.phase = Phase::Over;
            } else {
                self.reset_movers();
                self.phase = Phase::Ready(READY_MS);
            }
        }
    }

    fn steer(&mut self) {
        // The latest direction that leads somewhere wins, so a turn can be held before its node
        let wants: Vec<Button> = self.tapped.into_iter().chain(self.held.iter().rev().copied()).collect();
        if let Some(d) = self.plug.going {
            if wants.first() == Some(&opposite(d)) {
                self.plug.turn_back();
                self.tapped = None;
            }
            return;
        }
        self.tapped = None;
        if let Some(d) = wants.into_iter().find(|&d| self.board.next(self.plug.node, d).is_some()) {
            self.plug.go(d);
        }
    }

    fn open(&self) -> bool {
        self.steps.iter().all(Option::is_none)
    }

    /// The step that would keep the streak going.
    fn wanted(&self) -> usize {
        self.last_step.map_or(0, |s| s + 1)
    }

    fn pick_up(&mut self) {
        let Some(s) = self.steps.iter().position(|&at| at == Some(self.plug.node)) else { return };
        self.streak = if s == self.wanted() { (self.streak + 1).min(8) } else { 1 };
        self.steps[s] = None;
        self.last_step = Some(s);
        self.add_score(10 * self.streak);
        if self.steps.iter().flatten().count() % 4 == 0 {
            self.mutes = (self.mutes + 1).min(MAX_MUTES);
        }
    }

    fn add_score(&mut self, points: u32) {
        self.score = self.score.saturating_add(points);
        self.best = self.best.max(self.score);
    }

    fn next_level(&mut self) {
        self.add_score(100 * self.level);
        self.level += 1;
        self.board = Board::new(&mut self.rng);
        self.lay_out();
        self.phase = Phase::Ready(READY_MS);
    }

    fn move_noise(&mut self, dt: u32) {
        let mut dist = None;
        for n in &mut self.noise {
            if n.muted_ms > 0 {
                n.muted_ms = n.muted_ms.saturating_sub(dt);
                continue;
            }
            if n.at.going.is_none() {
                let mut exits = self.board.exits(n.at.node);
                // HUM loses the scent now and then, which leaves a way out of a corner
                let d = if n.hum && self.rng.below(4) != 0 {
                    let dist = dist.get_or_insert_with(|| self.board.distances(self.plug.node));
                    exits.into_iter().min_by_key(|&d| beside(n.at.node, d).map(|m| dist[m]))
                } else {
                    if exits.len() > 1 {
                        exits.retain(|&d| d != opposite(n.at.facing));
                    }
                    Some(exits[self.rng.below(exits.len())])
                };
                if let Some(d) = d {
                    n.at.go(d);
                }
            }
            n.at.advance(dt);
        }
    }

    /// `help` is the line of controls along the bottom, and `start` how to begin.
    pub(crate) fn render(&self, fb: &mut Framebuffer, help: &str, start: &str, t: &Theme) {
        fb.clear(t.bg);
        self.render_status(fb, t);
        self.render_board(fb, t);
        for n in &self.noise {
            self.render_noise(fb, n, t);
        }
        self.render_plug(fb, t);
        if let Some((at, ms)) = self.pulse {
            ring(fb, at, MUTE_RADIUS * ms as i32 / PULSE_MS as i32, t.cyan);
        }
        match self.phase {
            Phase::Intro => panel(
                fb,
                &[
                    ("LOST SIGNAL", t.accent),
                    ("COLLECT STEPS 0 TO F, THEN PLUG", t.fg),
                    ("INTO OUT. IN ORDER SCORES MORE.", t.fg),
                    ("KEEP AWAY FROM THE NOISE.", t.fg),
                    (start, t.green),
                ],
                t,
            ),
            Phase::Ready(_) => panel(fb, &[(&format!("LEVEL {}", self.level), t.accent)], t),
            Phase::Over => panel(
                fb,
                &[("SIGNAL LOST", t.red), (&format!("SCORE {}", self.score), t.fg), (start, t.green)],
                t,
            ),
            Phase::Play => {}
        }
        fb.fill_rect(0, 227, FB_W, 1, t.border);
        fb.draw_str_px(7, 230, help, t.dim, None);
    }

    fn render_status(&self, fb: &mut Framebuffer, t: &Theme) {
        fb.draw_str_px(8, 5, &format!("LEVEL {}", self.level), t.accent, None);
        fb.draw_str_px(80, 5, &format!("SCORE {:05}", self.score), t.fg, None);
        if self.streak > 1 {
            fb.draw_str_px(152, 5, &format!("X{}", self.streak), t.green, None);
        }
        fb.draw_str_px(246, 5, &format!("BEST {:05}", self.best), t.dim, None);
        for (s, at) in self.steps.iter().enumerate() {
            let x = 8 + s * 9 + s / 4 * 4;
            if at.is_none() {
                fb.fill_rect(x, 19, 7, 7, t.green);
            } else {
                fb.draw_rect_outline(x, 19, 7, 7, t.border_hi);
            }
        }
        fb.draw_str_px(178, 19, &format!("MUTE {}", self.mutes), t.cyan, None);
        fb.draw_str_px(258, 19, &format!("LIVES {}", self.lives), t.fg, None);
        fb.fill_rect(0, 31, FB_W, 1, t.border);
    }

    fn render_board(&self, fb: &mut Framebuffer, t: &Theme) {
        for n in 0..NODES {
            let (x, y) = node_px(n);
            let (x, y) = (x as usize, y as usize);
            if self.board.next(n, Button::Right).is_some() {
                fb.fill_rect(x, y - 1, GAP as usize, 3, t.border);
            }
            if self.board.next(n, Button::Down).is_some() {
                fb.fill_rect(x - 1, y, 3, GAP as usize, t.border);
            }
        }
        for n in 0..NODES {
            let (x, y) = node_px(n);
            fb.fill_rect(x as usize - 2, y as usize - 2, 5, 5, t.border_hi);
        }
        let lit = self.open() && self.clock / 200 % 2 == 0;
        for (n, label, col) in [(IN, "IN", t.border_hi), (OUT, "OUT", if lit { t.green } else { t.border_hi })] {
            let (x, y) = node_px(n);
            ring(fb, (x, y), 8, col);
            ring(fb, (x, y), 7, col);
            let half = label.len() as i32 * 3;
            fb.draw_str_px((x - half).clamp(1, FB_W as i32 - half * 2) as usize, y as usize - 17, label, col, Some(t.bg));
        }
        for (s, at) in self.steps.iter().enumerate() {
            let Some(n) = at else { continue };
            let (x, y) = node_px(*n);
            let (x, y) = (x as usize, y as usize);
            let ch = char::from_digit(s as u32, 16).unwrap_or('?').to_ascii_uppercase();
            // The one that keeps the streak going stands out
            let (fg, bg) = if s == self.wanted() { (t.on_accent, t.accent) } else { (t.cyan, t.panel) };
            fb.fill_rect(x - 5, y - 6, 11, 13, bg);
            fb.draw_rect_outline(x - 5, y - 6, 11, 13, if s == self.wanted() { t.accent } else { t.border_hi });
            fb.draw_char_px(x - 2, y - 3, ch, fg, None);
        }
    }

    /// A jagged scribble, which lies flat while muted.
    fn render_noise(&self, fb: &mut Framebuffer, n: &Noise, t: &Theme) {
        let (x, y) = n.at.px();
        // Stirs just before it wakes
        let still = n.muted_ms > 800 || (n.muted_ms > 0 && self.clock / 100 % 2 == 0);
        if still {
            for dy in [-1, 0, 1] {
                fb.draw_line(x - 7, y + dy, x + 7, y + dy, t.dim);
            }
            return;
        }
        let col = if n.hum { t.red } else { t.orange };
        let wobble = (self.clock / 70) as i32;
        let height = |i: i32| {
            if n.hum {
                // A steady wave
                [0, 5, 7, 5, 0, -5, -7, -5][(i + wobble).rem_euclid(8) as usize]
            } else {
                // Loose crackle
                let h = 2 + (i * 7 + wobble * 5).rem_euclid(6);
                if i % 2 == 0 { h } else { -h }
            }
        };
        for i in 0..8 {
            let (a, b) = (x - 8 + i * 2, x - 6 + i * 2);
            fb.draw_line(a, y + height(i), b, y + height(i + 1), col);
            fb.draw_line(a, y + height(i) + 1, b, y + height(i + 1) + 1, col);
        }
    }

    /// A jack plug, tip first.
    fn render_plug(&self, fb: &mut Framebuffer, t: &Theme) {
        let (x, y) = self.plug.px();
        let (dx, dy) = match self.plug.facing {
            Button::Up => (0, -1),
            Button::Down => (0, 1),
            Button::Left => (-1, 0),
            _ => (1, 0),
        };
        let mut part = |along: i32, half: i32, c: Color| {
            let (cx, cy) = (x + dx * along, y + dy * along);
            fb.fill_rect((cx - half) as usize, (cy - half) as usize, half as usize * 2 + 1, half as usize * 2 + 1, c);
        };
        for i in 4..8 {
            part(i, 1, t.fg);
        }
        part(9, 1, t.accent);
        part(-3, 4, t.accent);
        part(1, 4, t.accent);
        part(-3, 1, t.on_accent);
    }
}

fn ring(fb: &mut Framebuffer, (cx, cy): (i32, i32), r: i32, c: Color) {
    let points = (r * 7).max(8);
    for i in 0..points {
        let a = i as f32 / points as f32 * std::f32::consts::TAU;
        let (x, y) = (cx + (a.cos() * r as f32).round() as i32, cy + (a.sin() * r as f32).round() as i32);
        if (0..FB_W as i32).contains(&x) && (32..227.min(FB_H as i32)).contains(&y) {
            fb.set_pixel(x as usize, y as usize, c);
        }
    }
}

/// Centred lines of text in a box over the board.
fn panel(fb: &mut Framebuffer, lines: &[(&str, Color)], t: &Theme) {
    let widest = lines.iter().map(|l| l.0.chars().count()).max().unwrap_or(0);
    let (w, h) = (widest * 6 + 24, lines.len() * 14 + 16);
    let (x, y) = ((FB_W - w) / 2, 130 - h / 2);
    fb.fill_rect(x, y, w, h, t.panel);
    fb.draw_rect_outline(x, y, w, h, t.accent);
    for (i, (line, c)) in lines.iter().enumerate() {
        fb.draw_str_px((FB_W - line.chars().count() * 6) / 2, y + 12 + i * 14, line, *c, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ProjectSubView, Screen, UiAction, UiState};
    use domtracker_core::io::create_demo_project;

    fn playing(seed: u32) -> Game {
        let mut g = Game::new(seed, 0);
        g.phase = Phase::Play;
        g
    }

    #[test]
    fn every_board_is_connected_without_dead_ends() {
        let mut rng = Rng(7);
        for _ in 0..200 {
            let b = Board::new(&mut rng);
            assert!(b.distances(IN).iter().all(|&d| d < NODES));
            assert!((0..NODES).all(|n| b.exits(n).len() >= 2));
        }
    }

    #[test]
    fn a_tap_moves_one_node_and_can_be_let_go_before_the_next_frame() {
        let mut g = playing(3);
        g.noise.clear();
        let d = g.board.exits(IN)[0];
        g.button(d, true);
        g.button(d, false);
        g.tick(1000);
        assert_eq!((g.plug.node, g.plug.going), (beside(IN, d).unwrap(), None));
    }

    #[test]
    fn collecting_everything_then_reaching_out_clears_the_level() {
        let mut g = playing(5);
        g.noise.clear();
        g.plug.node = OUT;
        g.play(1);
        assert_eq!(g.level, 1, "OUT is shut until every step is picked up");
        for s in 0..STEPS {
            g.plug.node = g.steps[s].unwrap();
            g.pick_up();
        }
        // 10 to 80, then 80 for each of the rest
        assert_eq!((g.score, g.mutes), (360 + 8 * 80, MAX_MUTES));
        g.plug.node = OUT;
        g.play(1);
        assert_eq!((g.level, g.score, g.open()), (2, 1100, false));
        assert_eq!(g.phase, Phase::Ready(READY_MS));
    }

    #[test]
    fn noise_costs_a_life_unless_muted() {
        let mut g = playing(9);
        g.noise.truncate(1);
        g.noise[0].at.node = IN;
        g.button(Button::Edit, true);
        g.play(16);
        assert_eq!((g.lives, g.mutes), (3, 0));
        g.noise[0].muted_ms = 0;
        g.play(1);
        assert_eq!((g.lives, g.phase), (2, Phase::Ready(READY_MS)));
        g.lives = 1;
        g.phase = Phase::Play;
        g.noise[0].at.node = IN;
        g.play(1);
        assert_eq!(g.phase, Phase::Over);
        g.button(Button::Edit, true);
        assert_eq!((g.lives, g.phase), (3, Phase::Ready(READY_MS)));
    }

    #[test]
    fn plays_and_draws_with_any_input() {
        let mut fb = Framebuffer::new();
        let t = crate::framebuffer::ThemeId::Wave.palette();
        for seed in 0..8 {
            let mut g = Game::new(seed, 0);
            g.level = 1 + seed * 5;
            let mut rng = Rng(seed + 1);
            g.render(&mut fb, "", "", &t);
            for i in 0..2000 {
                let btn = [DIRS[0], DIRS[1], DIRS[2], DIRS[3], Button::Edit][rng.below(5)];
                g.button(btn, rng.below(3) != 0);
                g.tick(rng.below(101) as u32);
                // Drawing is most of the work, and changes little from one frame to the next
                if i % 20 == 0 {
                    g.render(&mut fb, "", "", &t);
                }
            }
        }
    }

    #[test]
    fn hammering_edit_opens_it_and_leaving_changes_nothing() {
        let mut p = create_demo_project(44100);
        let mut ui = UiState { screen: Screen::Project, project_sub: ProjectSubView::TimeStats, ..Default::default() };
        let mut tap = |ui: &mut UiState, btn| {
            let action = ui.set_button(btn, true, &mut p);
            ui.set_button(btn, false, &mut p);
            action
        };
        // Slow presses don't count, and don't leave the page either
        for _ in 0..HAMMER_TAPS * 2 {
            tap(&mut ui, Button::Edit);
            ui.tick_frame(HAMMER_MS + 1);
        }
        assert!(ui.game.is_none() && ui.project_sub == ProjectSubView::TimeStats);
        for _ in 0..HAMMER_TAPS {
            assert!(ui.game.is_none());
            tap(&mut ui, Button::Edit);
            ui.tick_frame(150);
        }
        assert!(ui.game.is_some() && !ui.allows_repeat());
        tap(&mut ui, Button::Edit);
        assert_eq!(ui.game.as_ref().unwrap().phase, Phase::Intro, "a leftover press doesn't skip the rules");
        ui.tick_frame(SETTLE_MS);
        assert!(matches!(tap(&mut ui, Button::Play), UiAction::TogglePlaySong { .. }));
        for btn in [Button::Edit, Button::Shift, Button::Select, Button::Alt, Button::Left] {
            assert!(matches!(tap(&mut ui, btn), UiAction::None));
        }
        ui.tick_frame(2000);
        tap(&mut ui, Button::Opt);
        assert!(ui.game.is_none() && !ui.dirty);
        assert_eq!((ui.screen, ui.project_sub), (Screen::Project, ProjectSubView::TimeStats));
    }

    #[test]
    fn the_best_score_is_kept_with_the_settings() {
        let mut ui = UiState::default();
        assert!(!ui.settings_text().contains("SIGNAL"));
        ui.game_best = 420;
        let mut other = UiState::default();
        other.apply_settings(&ui.settings_text());
        assert_eq!(other.game_best, 420);
    }
}
