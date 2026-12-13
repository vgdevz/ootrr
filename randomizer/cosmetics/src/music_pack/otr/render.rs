use super::rom::Tables;
use super::seq::{Fonts, Player};

pub const RATE: usize = 32000;
const UPDATES: usize = 180;
const ECHO: usize = 3072;
const DECAY: f32 = 0.375;
/// How long a tune plays while its loop is looked for. A tune made from a MIDI file often starts
/// its channels, waits out the whole song in one delay (up to 32767 ticks: minutes), and only
/// then jumps back to the start.
const NO_LOOP_SECONDS: usize = 360;
const FANFARE_SECONDS: usize = 15;
/// The longest render. A loop is played a second time when that fits, so the audio at the loop
/// point carries the echo and held notes of the pass before; a longer loop ends where the
/// sequence jumps back.
const MOST_SECONDS: usize = 600;
/// A loop that starts this early (seconds) goes back to the start of the song.
const START_SECONDS: usize = 2;

pub struct Take {
    pub audio: Vec<[f32; 2]>,
    pub repeat: Option<(usize, usize)>,
}

fn sample_at(update: usize) -> usize {
    update * RATE / UPDATES
}

fn fade(audio: &mut [[f32; 2]]) {
    for (i, frame) in audio.iter_mut().rev().take(RATE).enumerate() {
        let gain: f32 = i as f32 / RATE as f32;
        frame[0] *= gain;
        frame[1] *= gain;
    }
}

pub fn render(data: &[u8], sets: &[u8], fonts: &Fonts, tables: &Tables, fanfare: bool) -> Take {
    let mut p: Player = Player::new(data, sets, fonts, tables);
    let mut audio: Vec<[f32; 2]> = Vec::new();
    let mut ring: Vec<[f32; 2]> = vec![[0.0; 2]; ECHO];
    let mut at: usize = 0;
    let mut quiet: usize = 0;
    let mut turn: Option<(usize, usize)> = None;
    for k in 0..MOST_SECONDS * UPDATES {
        p.now = k;
        let n: usize = sample_at(k + 1) - sample_at(k);
        p.update();
        let mut dry: Vec<[f32; 2]> = vec![[0.0; 2]; n];
        let mut wet: Vec<[f32; 2]> = vec![[0.0; 2]; n];
        p.mix(&mut dry, &mut wet);
        for (d, w) in dry.iter_mut().zip(wet) {
            let echo: [f32; 2] = ring[at];
            ring[at] = [echo[0] * DECAY + w[0], echo[1] * DECAY + w[1]];
            at = (at + 1) % ECHO;
            d[0] += echo[0];
            d[1] += echo[1];
        }
        audio.extend(dry);
        if p.done {
            quiet += 1;
            if quiet > UPDATES && !p.sounding() {
                break;
            }
        }
        if !fanfare && turn.is_none() {
            // A loop back to the start (nothing before it to echo) or one too long to play twice
            // loops the first pass.
            turn = p.repeat.map(|(first, now)| if first > START_SECONDS * UPDATES && now + (now - first) <= MOST_SECONDS * UPDATES { (now, now + (now - first)) } else { (first, now) });
        }
        match turn {
            Some((_, end)) if k + 1 >= end => break,
            // No loop was found: the stream loops whole, so a tune still playing fades out
            // rather than jumping back mid-note.
            None if k + 1 >= NO_LOOP_SECONDS * UPDATES => {
                if !p.done {
                    fade(&mut audio);
                }
                break;
            }
            _ => {}
        }
        if fanfare && k + 1 >= FANFARE_SECONDS * UPDATES {
            fade(&mut audio);
            break;
        }
    }
    let repeat: Option<(usize, usize)> = turn.map(|(a, b)| (sample_at(a), sample_at(b))).filter(|r| r.1 <= audio.len() && r.0 < r.1);
    if let Some((_, end)) = repeat {
        audio.truncate(end);
    }
    Take { audio, repeat }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tune_that_waits_out_a_long_song_before_jumping_back_loops_there() {
        // tempo 120, delay 0x4000 ticks (about 170 s), then jump back to the start.
        let data: Vec<u8> = vec![0xDD, 0x78, 0xFD, 0xC0, 0x00, 0xFB, 0x00, 0x00];
        let fonts: Fonts = Fonts::new();
        let mut args: [u8; 80] = [0; 80];
        args[usize::from(0xFB_u8 - 0xB0)] = 0x81;
        let tables: Tables = Tables { velocity: [0; 16], gate: [0; 16], args, envelope: vec![(-1, 0)].into() };
        let take: Take = render(&data, &[0], &fonts, &tables, false);
        let (start, end): (usize, usize) = take.repeat.unwrap_or_else(|| panic!("no loop; rendered {} s", take.audio.len() / RATE));
        assert!(start < RATE, "it loops back to the start: {start}");
        assert!(end > 150 * RATE && end < 200 * RATE, "{end}");
        assert_eq!(take.audio.len(), end, "one pass, cut where it jumps back");
    }

    #[test]
    fn a_fanfare_that_never_ends_is_cut_and_fades_out() {
        let endless: [u8; 4] = [0xFD, 0x7F, 0xFB, 0x00];
        let data: Vec<u8> = [&endless[..], &[0x00]].concat();
        let fonts: Fonts = Fonts::new();
        let mut args: [u8; 80] = [0; 80];
        args[usize::from(0xFB_u8 - 0xB0)] = 0x81;
        let tables: Tables = Tables { velocity: [0; 16], gate: [0; 16], args, envelope: vec![(-1, 0)].into() };
        let take: Take = render(&data, &[0], &fonts, &tables, true);
        assert!(take.audio.len() <= FANFARE_SECONDS * RATE);
        assert!(take.repeat.is_none());
        let mut full: Vec<[f32; 2]> = vec![[1.0, 1.0]; RATE * 2];
        fade(&mut full);
        assert_eq!(full[0], [1.0, 1.0]);
        assert_eq!(full[RATE * 2 - 1], [0.0, 0.0]);
    }
}
