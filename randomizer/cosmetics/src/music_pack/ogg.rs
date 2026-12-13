//! Ogg songs (Vorbis or Opus): a loose `.ogg` file in the song folder, or the audio of a
//! streamed-audio music pack (Ship of Harkinian's packs hold Opus, one file per channel). Loop
//! points come from the file's `LOOPSTART` / `LOOPEND` / `LOOPLENGTH` tags (in samples), as game
//! music rips and RPG Maker songs carry them.

use std::io::Cursor;

use lewton::inside_ogg::OggStreamReader;
use ogg::PacketReader;
use opus_rs::OpusDecoder;

use super::bwav::Wav;
use crate::error::{Error as E, Res};

/// The most samples per channel read (an hour at 48 kHz): a longer file is refused later anyway.
const MOST: usize = 48_000 * 3600;
/// Opus always decodes at this rate.
const OPUS_RATE: u32 = 48_000;
/// The longest Opus frame, in samples per channel at 48 kHz (120 ms).
const OPUS_FRAME: usize = 5760;

/// Whether bytes are an Ogg file.
pub fn is_ogg(b: &[u8]) -> bool {
    b.starts_with(b"OggS")
}

/// A tag's number, by name, case ignored.
fn tag(tags: &[(String, String)], name: &str) -> Option<u64> {
    tags.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).and_then(|(_, v)| v.trim().parse().ok())
}

/// The loop (first and last sample) the tags give, for a song of `len` samples.
pub fn loop_tags(tags: &[(String, String)], len: u64) -> Option<(u64, u64)> {
    let start: u64 = tag(tags, "LOOPSTART")?;
    let end: u64 = match (tag(tags, "LOOPEND"), tag(tags, "LOOPLENGTH")) {
        (Some(e), _) => e,
        (None, Some(l)) => start + l,
        (None, None) => len,
    };
    let last: u64 = end.min(len).checked_sub(1)?;
    (last > start).then_some((start, last))
}

/// The tags of a Vorbis-style comment block (`OpusTags` and Vorbis comments share it), from
/// just after its magic.
fn comments(b: &[u8]) -> Vec<(String, String)> {
    let u32_at = |at: usize| -> Option<usize> { Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize) };
    let mut out: Vec<(String, String)> = Vec::new();
    let Some(vendor) = u32_at(0) else {
        return out;
    };
    let mut at: usize = 4 + vendor;
    let Some(n) = u32_at(at) else {
        return out;
    };
    at += 4;
    for _ in 0..n.min(1000) {
        let Some(len) = u32_at(at) else {
            break;
        };
        let Some(text) = b.get(at + 4..at + 4 + len) else {
            break;
        };
        if let Some((k, v)) = String::from_utf8_lossy(text).split_once('=') {
            out.push((k.to_string(), v.to_string()));
        }
        at += 4 + len;
    }
    out
}

/// Decodes an Ogg Opus file: channels (-1..1) at 48 kHz with the pre-skip and end trimmed as
/// the stream says, the output gain applied, and the loop its tags give.
fn read_opus(b: &[u8]) -> Res<Wav> {
    let bad = |e: &dyn std::fmt::Display| E::Msg(format!("the Ogg Opus audio is damaged ({e})"));
    let mut r: PacketReader<Cursor<&[u8]>> = PacketReader::new(Cursor::new(b));
    let head: Vec<u8> = r.read_packet().map_err(|e| bad(&e))?.ok_or(E::Format("the Ogg file has no audio"))?.data;
    if !head.starts_with(b"OpusHead") || head.len() < 19 {
        return Err(E::Format("not an Ogg Opus file"));
    }
    let n: usize = head[9] as usize;
    let skip: usize = u16::from_le_bytes([head[10], head[11]]) as usize;
    let gain: f32 = 10f32.powf(i16::from_le_bytes([head[16], head[17]]) as f32 / (20.0 * 256.0));
    if head[18] != 0 || !(1..=2).contains(&n) {
        return Err(E::Format("it is surround Ogg Opus audio; only mono and stereo can be used"));
    }
    let tags: Vec<(String, String)> = match r.read_packet().map_err(|e| bad(&e))? {
        Some(p) if p.data.starts_with(b"OpusTags") => comments(&p.data[8..]),
        _ => Vec::new(),
    };
    let mut dec: OpusDecoder = OpusDecoder::new(OPUS_RATE as i32, n).map_err(|e| bad(&e))?;
    let mut buf: Vec<f32> = vec![0.0; OPUS_FRAME * n];
    let mut ch: Vec<Vec<f32>> = vec![Vec::new(); n];
    let mut last: u64 = 0;
    while let Some(p) = r.read_packet().map_err(|e| bad(&e))? {
        let got: usize = dec.decode(&p.data, OPUS_FRAME, &mut buf).map_err(|e| bad(&e))?;
        for (i, x) in buf[..got * n].iter().enumerate() {
            ch[i % n].push(x * gain);
        }
        if p.last_in_page() && p.absgp_page() != u64::MAX {
            last = p.absgp_page();
        }
        if ch[0].len() > MOST {
            return Err(E::Format("the Ogg file is too long"));
        }
    }
    let end: usize = if last as usize > skip { (last as usize).min(ch[0].len()) } else { ch[0].len() };
    for c in &mut ch {
        c.truncate(end);
        c.drain(..skip.min(c.len()));
    }
    if ch[0].is_empty() {
        return Err(E::Format("the Ogg file has no audio"));
    }
    let len: u64 = ch[0].len() as u64;
    Ok(Wav { rate: OPUS_RATE, lp: loop_tags(&tags, len), ch })
}

/// Whether an Ogg file holds Opus audio.
pub fn is_opus(b: &[u8]) -> bool {
    b.windows(8).take(128).any(|w| w == b"OpusHead")
}

/// Decodes an Ogg Vorbis or Opus file to channels (-1..1), its rate and the loop its tags give.
pub fn read(b: &[u8]) -> Res<Wav> {
    if !is_ogg(b) {
        return Err(E::Format("not an Ogg file"));
    }
    if is_opus(b) {
        return read_opus(b);
    }
    let mut r: OggStreamReader<Cursor<&[u8]>> = OggStreamReader::new(Cursor::new(b)).map_err(|e| E::Msg(format!("it is not Ogg Vorbis audio that can be read ({e})")))?;
    let n: usize = r.ident_hdr.audio_channels as usize;
    let rate: u32 = r.ident_hdr.audio_sample_rate;
    if n == 0 || rate == 0 {
        return Err(E::Format("the Ogg file has no audio"));
    }
    let tags: Vec<(String, String)> = r.comment_hdr.comment_list.clone();
    let mut ch: Vec<Vec<f32>> = vec![Vec::new(); n];
    while let Some(p) = r.read_dec_packet_generic::<Vec<Vec<f32>>>().map_err(|e| E::Msg(format!("the Ogg audio is damaged ({e})")))? {
        for (out, got) in ch.iter_mut().zip(p) {
            out.extend(got);
        }
        if ch[0].len() > MOST {
            return Err(E::Format("the Ogg file is too long"));
        }
    }
    let len: u64 = ch[0].len() as u64;
    Ok(Wav { rate, lp: loop_tags(&tags, len), ch })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An Ogg Opus file of a mono tone at `hz`, `seconds` long, with these tags: made with the
    /// Opus encoder, so no audio file is needed.
    pub(crate) fn opus_tone(hz: f32, seconds: f32, tags: &[(&str, &str)]) -> Vec<u8> {
        const FRAME: usize = 960;
        const SKIP: u16 = 312;
        let mut enc = opus_rs::OpusEncoder::new(48_000, 1, opus_rs::Application::Audio).unwrap();
        let mut out: Vec<u8> = Vec::new();
        let mut w = ogg::PacketWriter::new(&mut out);
        let mut head: Vec<u8> = b"OpusHead".to_vec();
        head.push(1);
        head.push(1);
        head.extend(SKIP.to_le_bytes());
        head.extend(48_000u32.to_le_bytes());
        head.extend(0i16.to_le_bytes());
        head.push(0);
        w.write_packet(head.into_boxed_slice(), 7, ogg::PacketWriteEndInfo::EndPage, 0).unwrap();
        let mut t: Vec<u8> = b"OpusTags".to_vec();
        t.extend(4u32.to_le_bytes());
        t.extend(b"test");
        t.extend((tags.len() as u32).to_le_bytes());
        for (k, v) in tags {
            let kv: String = format!("{k}={v}");
            t.extend((kv.len() as u32).to_le_bytes());
            t.extend(kv.as_bytes());
        }
        w.write_packet(t.into_boxed_slice(), 7, ogg::PacketWriteEndInfo::EndPage, 0).unwrap();
        let total: usize = (seconds * 48_000.0) as usize + SKIP as usize;
        let frames: usize = total.div_ceil(FRAME);
        let mut buf: Vec<u8> = vec![0; 4000];
        for f in 0..frames {
            let pcm: Vec<f32> = (0..FRAME).map(|i| ((f * FRAME + i) as f32 * hz * std::f32::consts::TAU / 48_000.0).sin() * 0.5).collect();
            let n: usize = enc.encode(&pcm, FRAME, &mut buf).unwrap();
            let last: bool = f + 1 == frames;
            let gp: u64 = if last { total as u64 } else { ((f + 1) * FRAME) as u64 };
            let end = if last { ogg::PacketWriteEndInfo::EndStream } else { ogg::PacketWriteEndInfo::NormalPacket };
            w.write_packet(buf[..n].to_vec().into_boxed_slice(), 7, end, gp).unwrap();
        }
        drop(w);
        out
    }

    #[test]
    fn an_opus_file_decodes_trimmed_to_its_length_with_its_loop_tags() {
        let b: Vec<u8> = opus_tone(440.0, 1.5, &[("LOOPSTART", "4800"), ("LOOPEND", "48000")]);
        assert!(is_opus(&b));
        let w: Wav = read(&b).unwrap();
        assert_eq!((w.ch.len(), w.rate, w.lp), (1, 48_000, Some((4800, 47_999))));
        assert_eq!(w.ch[0].len(), 72_000, "pre-skip and end trimmed");
        let p: f64 = pitch(&w.ch[0][4800..], w.rate);
        assert!((p - 440.0).abs() < 10.0, "{p}");
    }

    fn tags(t: &[(&str, &str)]) -> Vec<(String, String)> {
        t.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn loop_tags_give_the_first_and_last_sample() {
        assert_eq!(loop_tags(&tags(&[("LOOPSTART", "100"), ("LOOPLENGTH", "900")]), 5000), Some((100, 999)));
        assert_eq!(loop_tags(&tags(&[("loopstart", "100"), ("LoopEnd", "2000")]), 5000), Some((100, 1999)));
        assert_eq!(loop_tags(&tags(&[("LOOPSTART", "100")]), 5000), Some((100, 4999)), "no end loops to the end");
        assert_eq!(loop_tags(&tags(&[("LOOPSTART", "100"), ("LOOPEND", "90000")]), 5000), Some((100, 4999)), "an end past the song is cut");
        assert_eq!(loop_tags(&tags(&[("LOOPEND", "100")]), 5000), None, "no start, no loop");
        assert_eq!(loop_tags(&tags(&[("LOOPSTART", "x")]), 5000), None);
        assert_eq!(loop_tags(&tags(&[("LOOPSTART", "6000")]), 5000), None, "a start past the end");
    }

    /// A short stereo Ogg Vorbis tone: 440 Hz left, 660 Hz right, at 44100 Hz.
    pub const SINE: &[u8] = include_bytes!("testdata/sine-stereo.ogg");

    /// The pitch of a channel, by its rising zero crossings.
    fn pitch(c: &[f32], rate: u32) -> f64 {
        let ups: usize = c.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        ups as f64 * rate as f64 / c.len() as f64
    }

    #[test]
    fn a_vorbis_file_decodes_to_its_channels_and_rate() {
        let w: Wav = read(SINE).unwrap();
        assert_eq!((w.ch.len(), w.rate, w.lp), (2, 44100, None));
        assert!(w.ch[0].len() > 4410 && w.ch[0].len() == w.ch[1].len(), "{}", w.ch[0].len());
        let (l, r): (f64, f64) = (pitch(&w.ch[0], w.rate), pitch(&w.ch[1], w.rate));
        assert!((l - 440.0).abs() < 10.0 && (r - 660.0).abs() < 10.0, "{l} {r}");
        assert!(w.ch[0].iter().all(|x| x.abs() <= 1.0));
    }

    #[test]
    fn other_files_and_opus_are_refused_plainly() {
        assert!(read(b"RIFF....WAVE").is_err());
        let mut opus: Vec<u8> = b"OggS".to_vec();
        opus.extend([0; 24]);
        opus.extend(b"OpusHead");
        assert!(read(&opus).is_err(), "a broken Opus file is refused");
        assert!(read(b"OggS not really").is_err());
    }
}
