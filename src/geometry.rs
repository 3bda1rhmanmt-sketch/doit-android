//! Path data for the progress ring and the liquid surface, in a 100x100 view box.
use std::f32::consts::{PI, TAU};
use std::fmt::Write;

pub fn arc(progress: f32) -> String {
    const R: f32 = 44.0;
    let p = progress.clamp(0.0, 1.0);
    if p <= 0.002 {
        return String::new();
    }
    if p >= 0.998 {
        return "M 50 6 A 44 44 0 1 1 50 94 A 44 44 0 1 1 50 6".into();
    }
    let angle = p * TAU - PI / 2.0;
    let large = i32::from(p > 0.5);
    format!(
        "M 50 6 A {R} {R} 0 {large} 1 {:.3} {:.3}",
        50.0 + R * angle.cos(),
        50.0 + R * angle.sin()
    )
}

/// The part of a circle below a gently waving surface. `level` is 0 (empty) to 1 (full).
/// `sound` is how much bass, middle and high the music has right now; each makes its own
/// size of wave. All zero leaves the calm surface.
pub fn liquid(level: f32, phase: f32, sound: [f32; 3]) -> String {
    const R: f32 = 49.0;
    const STEPS: usize = 60;
    let level = level.clamp(0.02, 0.98);
    // Height of the still surface relative to the centre (positive is downwards).
    let depth = R - level * 2.0 * R;
    let half_width = (R * R - depth * depth).sqrt();
    let edge = (depth / R).asin();
    let mut path = String::with_capacity(1800);
    for i in 0..=STEPS {
        let t = i as f32 / STEPS as f32;
        let x = 50.0 - half_width + 2.0 * half_width * t;
        let wave = (x * 0.085 + phase).sin() * 2.6 + (x * 0.17 - phase * 1.7).sin() * 1.1;
        let [bass, mid, high] = sound;
        let wave = wave
            + (x * 0.075 + phase * 2.0).sin() * bass * 8.0
            + (x * 0.19 - phase * 3.1).sin() * mid * 4.5
            + (x * 0.46 + phase * 4.3).sin() * high * 2.4;
        // The wave fades out towards the glass so both ends meet the circle exactly.
        // A deep trough in nearly empty glass stops at the glass instead of leaving it.
        let floor = 50.0 + (R * R - (x - 50.0) * (x - 50.0)).max(0.0).sqrt();
        let y = (50.0 + depth + wave * (PI * t).sin()).min(floor);
        let command = if i == 0 { 'M' } else { 'L' };
        let _ = write!(path, "{command} {x:.2} {y:.2} ");
    }
    // Back along the bottom of the circle, from the right edge to the left one.
    for i in 1..STEPS {
        let angle = edge + (PI - 2.0 * edge) * i as f32 / STEPS as f32;
        let _ = write!(path, "L {:.2} {:.2} ", 50.0 + R * angle.cos(), 50.0 + R * angle.sin());
    }
    path.push('Z');
    path
}
