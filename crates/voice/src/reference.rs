//! The reference recording a voice is made from (design 6.4 and 6.9).
//!
//! A cloning model copies a voice from a short, clean recording of it. A person gives one
//! or more recordings, each read by [`crate::decode`] into one channel at
//! [`REFERENCE_RATE`] (24 kHz). [`pick`] chooses the clearest stretches of speech in them,
//! the dialog lets the person move them, and [`build`] joins the chosen stretches into the
//! one recording the engine is given. [`peaks`] gives the shape of a sound for the dialog to
//! draw, and [`speech_seconds`] says how much speech a file holds.
//!
//! # How speech is told from silence
//!
//! There is no model here, only how loud the sound is, 20 ms at a time:
//!
//! 1. The sound is cut into **frames** of 20 ms. A frame's level is its loudness (root mean
//!    square) in dB under full scale.
//! 2. The **noise floor** of a file is the level of its quietest frames: the level one frame
//!    in twenty is under. In a recording with pauses, that is the hiss of the room. It is
//!    never taken to be under -60 dB.
//! 3. A frame is **speech** when it is 9 dB or more over the noise floor.
//! 4. A recording with no pause in it has speech for its quietest frames, and rule 3 would
//!    ask too much of it. So a frame within 12 dB of the file's **loud level** is speech
//!    too, whatever the floor is. The loud level is the level one in twenty of the frames
//!    that pass rule 3 is over, or one in twenty of all frames when none pass.
//! 5. No frame under -60 dB is speech.
//!
//! This cannot tell speech from music, or from a steady hum that is all the file holds:
//! anything loud enough counts. A file has one noise floor, so when its room gets louder
//! part of the way, the louder part is not known to be the worse one. It is a measure of
//! how much there is to work with, and the person hears the result before they keep it.
//!
//! # How the parts are chosen
//!
//! 1. Each file is cut into **windows** of half a second. A window's score is the share of
//!    its frames that are speech, times how far its speech stands over the noise floor (30
//!    dB or more is the full score). So silence lowers a score, and so does a noisy room.
//! 2. A window is **clipped** when more than one sample in 500 is at or near full scale:
//!    the recording was too loud and its peaks are cut off. A clipped window is never
//!    chosen while any file has clean speech.
//! 3. A window can be used when half or more of it is speech. Windows that can be used and
//!    follow each other make a **stretch**. Its ends are moved to where its speech starts
//!    and stops, to the frame. A stretch under one second is left out.
//! 4. A stretch is worth its length times its windows' mean score, so a long clear stretch
//!    is worth most. Stretches are taken in that order until they add up to
//!    [`MAX_REFERENCE_SECONDS`]. The one that does not fit is cut to its clearest run of the
//!    length that is left.
//! 5. The parts are given by file, then by time. No two share any sound.

use crate::decode::{REFERENCE_RATE, clean};

/// The longest reference recording, in seconds, not counting the gaps between its parts.
///
/// Every request pays for the reference again: the model takes it in before it speaks, and
/// that takes longer the longer the reference is. In the check of cloning on the real
/// engine (design 5.1) it was about half a second for each second of reference on a busy
/// machine, and past about 10 seconds a longer reference made the voice no more like the
/// speaker. So it is 15 seconds, and not the 20 the design first gave.
pub const MAX_REFERENCE_SECONDS: f64 = 15.0;

/// The shortest reference recording a voice is made from, in seconds: the app refuses to
/// make a voice from less.
///
/// In the check of cloning on the real engine (design 5.1), one cloning model (Chatterbox
/// Turbo) did not stop when its reference was 1 or 3 seconds long: it ran on until it had
/// made as much sound as it may. With 5 seconds and more it worked. [`pick`] and [`build`]
/// still give what there is when that is less. The app's commands are where a voice is
/// refused, and they measure what [`build`] gave.
pub const MIN_REFERENCE_SECONDS: f64 = 5.0;

/// How much speech a person's files should hold in all, in seconds. With less, the screen
/// says that more speech would make a better voice, and still lets the person go on.
///
/// In the same check, a reference made the voice more like the speaker up to about 10
/// seconds, so files with less speech than that cannot give the best voice.
pub const MIN_SPEECH_SECONDS: f64 = 10.0;

/// The silence between two parts of a reference recording, in seconds.
pub const GAP_SECONDS: f64 = 0.2;

/// The shortest part [`pick`] gives, in seconds.
pub const MIN_PART_SECONDS: f64 = 1.0;

/// The most parts a reference recording has: as many of the shortest as fill the longest.
/// [`pick`] never gives more, and [`build`] uses no more.
pub const MAX_PARTS: usize = (MAX_REFERENCE_SECONDS / MIN_PART_SECONDS) as usize;

// The shortest part is no longer than the shortest reference, and that is no longer than
// the longest.
const _: () = assert!(
    MIN_PART_SECONDS <= MIN_REFERENCE_SECONDS && MIN_REFERENCE_SECONDS <= MAX_REFERENCE_SECONDS
);

/// The most values [`peaks`] gives, however many points it is asked for: more than any
/// screen is wide.
pub const MAX_PEAK_POINTS: usize = 8_192;

/// The version of the statement a person agrees to before a voice is made from audio. It
/// goes up when [`CONSENT_TEXT`] changes, and is kept with every voice.
pub const CONSENT_VERSION: u32 = 1;

/// The statement a person agrees to before a voice is made from audio.
pub const CONSENT_TEXT: &str = "This is my voice, or I have the speaker's permission to clone it. I won't use it to pretend to be someone or to deceive people.";

/// What the dialog says beside the statement.
pub const CONSENT_WARNING: &str =
    "Cloning a public figure, or anyone who has not agreed, is not allowed.";

/// Samples a second, as a count.
const RATE: usize = REFERENCE_RATE as usize;

/// Frames in a second: a frame is 20 ms.
const FRAMES_A_SECOND: usize = 50;

/// Samples in a frame.
const FRAME: usize = RATE / FRAMES_A_SECOND;

// A frame is a whole number of samples at every usual rate. At a rate where it is not, the
// frames of a second would add up to less than a second, and so would the shortest part.
const _: () = assert!(RATE.is_multiple_of(FRAMES_A_SECOND));

/// Frames in a window: half a second.
const WINDOW: usize = FRAMES_A_SECOND / 2;

/// Frames in the shortest part.
const MIN_PART_FRAMES: usize = (MIN_PART_SECONDS * FRAMES_A_SECOND as f64) as usize;

/// Frames in the longest reference recording.
const MAX_REFERENCE_FRAMES: usize = (MAX_REFERENCE_SECONDS * FRAMES_A_SECOND as f64) as usize;

/// The share of a file's frames that are quieter than its noise floor, and the share that
/// are louder than its loud level.
const OUTER_SHARE: f64 = 0.05;

/// No sound under this level is speech, in dB under full scale, and no noise floor is
/// taken to be lower.
const SILENCE_DB: f64 = -60.0;

/// How far over the noise floor a frame must be to be speech, in dB.
const SPEECH_OVER_FLOOR_DB: f64 = 9.0;

/// A frame this near the loud level is speech whatever the noise floor is, in dB.
const SPEECH_NEAR_LOUD_DB: f64 = 12.0;

/// How far over the noise floor a window's speech must be for the full score, in dB.
const FULL_SCORE_DB: f64 = 30.0;

/// The share of a window that must be speech for the window to be used.
const MIN_SPEECH_SHARE: f64 = 0.5;

/// A sample this high or higher, either way, is at or near full scale.
const CLIP_LEVEL: f32 = 0.985;

/// A window with a larger share of its samples at or near full scale is clipped.
const MAX_CLIPPED_SHARE: f64 = 0.002;

/// How long a part takes to come in and to go out, in samples: 5 ms.
const FADE: usize = RATE / 200;

/// The loudest sample of a reference recording, where 1.0 is full scale: 1 dB under it,
/// which is ten to the power of minus one twentieth.
const PEAK: f32 = 0.891_250_9;

/// A stretch of one file's sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    /// Which file, counted from zero.
    pub file: usize,
    /// Where the stretch starts, in seconds from the start of the file.
    pub start: f64,
    /// Where it ends.
    pub end: f64,
}

/// The shape of a sound, for drawing: `samples` cut into `points` slices of the same size,
/// one after another, and for each the size of its largest sample, from 0.0 to 1.0.
///
/// The answer has `points` values, but never more than [`MAX_PEAK_POINTS`], which is 8,192:
/// a caller that asks for more points gets 8,192 values, each for a larger slice of the
/// sound. No samples, or no points, give an empty list. With fewer samples than points,
/// each sample is shown at more than one point. A sample that is not a number counts as
/// silence.
pub fn peaks(samples: &[f32], points: usize) -> Vec<f32> {
    let points = points.min(MAX_PEAK_POINTS);
    if samples.is_empty() {
        return Vec::new();
    }
    // Where slice `n` starts. `usize` times `usize` fits a `u128`.
    let edge = |n: usize| (n as u128 * samples.len() as u128 / points as u128) as usize;
    (0..points)
        .map(|n| {
            let start = edge(n);
            let end = edge(n + 1).max(start + 1);
            samples[start..end]
                .iter()
                .map(|sample| clean(*sample).abs())
                .fold(0.0, f32::max)
        })
        .collect()
}

/// How many seconds of `samples` are speech: its speech frames, 20 ms each. The module's
/// first section says what a speech frame is. `samples` are one channel at
/// [`REFERENCE_RATE`].
pub fn speech_seconds(samples: &[f32]) -> f64 {
    let speech = Heard::of(samples).speech;
    let frames = speech.iter().filter(|speech| **speech).count();
    (frames * FRAME) as f64 / RATE as f64
}

/// The clearest stretches of speech in `files`, each one channel at [`REFERENCE_RATE`]: at
/// most [`MAX_REFERENCE_SECONDS`] in all, none shorter than [`MIN_PART_SECONDS`], by file
/// and then by time, and no two sharing any sound. The module's second section says how
/// they are chosen.
///
/// Fewer, longer parts are preferred to many short ones, and parts may come from more than
/// one file. With little speech in the files, less even than [`MIN_REFERENCE_SECONDS`], the
/// parts are what speech there is. Clipped speech is given only when no file has clean
/// speech. With no speech of a second or more, the list is empty.
pub fn pick(files: &[&[f32]]) -> Vec<Part> {
    let heard: Vec<Heard> = files.iter().map(|samples| Heard::of(samples)).collect();
    [false, true]
        .into_iter()
        .map(|clipped_too| choose(&heard, clipped_too))
        .find(|parts| !parts.is_empty())
        .unwrap_or_default()
}

/// The reference recording made of `parts` of `files`: 16-bit samples in one channel at
/// [`REFERENCE_RATE`], as the files are.
///
/// - The parts follow each other in the order given, with [`GAP_SECONDS`] of silence
///   between two. Each comes in and goes out over 5 ms, so that a join does not click.
/// - Silence is trimmed from both ends: the first part starts at its first speech and the
///   last part ends at its last. A part at either end that is all silence is dropped. So
///   parts that hold no speech at all give an empty recording.
/// - The loudest sample is brought to 1 dB under full scale, so nothing is clipped.
/// - It is never longer than [`MAX_REFERENCE_SECONDS`] and its gaps. The part that passes
///   that length is cut there and the parts after it are left out. No more than
///   [`MAX_PARTS`] parts are used, so there are fewer gaps than that.
/// - It may be shorter than [`MIN_REFERENCE_SECONDS`]: this gives what the parts hold, and
///   the caller measures it.
///
/// A part of a file that is not in `files`, one whose start or end is not a number, and one
/// that ends at or before its start are skipped. A part that starts before its file or ends
/// after it is cut to the file. No parts give an empty recording.
pub fn build(files: &[&[f32]], parts: &[Part]) -> Vec<i16> {
    // Each part as the samples it covers.
    let mut spans: Vec<Span> = parts
        .iter()
        .filter_map(|part| Span::of(part, files))
        .collect();
    let mut heard = HeardFiles::new(files);

    // Silence off the start.
    trim_start(&mut spans, &mut heard);

    // No more than the longest reference, in no more than the most parts.
    let mut left = MAX_REFERENCE_FRAMES * FRAME;
    spans.truncate(MAX_PARTS);
    for span in &mut spans {
        span.end = span.end.min(span.start + left);
        left -= span.end - span.start;
    }
    spans.retain(|span| span.end > span.start);

    // Silence off the end.
    trim_end(&mut spans, &mut heard);

    let mut sound: Vec<f32> = Vec::new();
    for (n, span) in spans.iter().enumerate() {
        if n > 0 {
            sound.resize(
                sound.len() + (GAP_SECONDS * RATE as f64).round() as usize,
                0.0,
            );
        }
        let from = sound.len();
        sound.extend(
            files[span.file][span.start..span.end]
                .iter()
                .copied()
                .map(clean),
        );
        fade(&mut sound[from..]);
    }

    let loudest = sound
        .iter()
        .fold(0f32, |most, sample| most.max(sample.abs()));
    // Sound that is all zeros stays as it is.
    let gain = if loudest > 0.0 {
        PEAK / loudest * f32::from(i16::MAX)
    } else {
        0.0
    };
    sound
        .iter()
        .map(|sample| (sample * gain).round() as i16)
        .collect()
}

/// How many seconds of `parts` of `files` the reference keeps: the parts as [`build`] cuts
/// them, the first from its first speech and the last to its last (a part at either end that
/// is all silence is dropped), without the gaps between them and before any limit. *Choose
/// the clip* counts this against [`MIN_REFERENCE_SECONDS`] and [`MAX_REFERENCE_SECONDS`]
/// (0.3.0, Task RW3): the silence at the ends of what was picked is not in the reference. The
/// parts that [`build`] skips are skipped here too.
pub fn kept_seconds(files: &[&[f32]], parts: &[Part]) -> f64 {
    let mut spans: Vec<Span> = parts
        .iter()
        .filter_map(|part| Span::of(part, files))
        .collect();
    let mut heard = HeardFiles::new(files);
    trim_start(&mut spans, &mut heard);
    trim_end(&mut spans, &mut heard);
    let samples: usize = spans.iter().map(|span| span.end - span.start).sum();
    samples as f64 / RATE as f64
}

/// Trims the silence off the start of `spans`: the first starts at its first speech, and
/// those before it that are all silence are dropped.
fn trim_start(spans: &mut Vec<Span>, heard: &mut HeardFiles) {
    let mut first = 0;
    while let Some(span) = spans.get_mut(first) {
        if let Some(start) = heard.speech(span.file).first_in(span.start, span.end) {
            span.start = start;
            break;
        }
        first += 1;
    }
    spans.drain(..first);
}

/// Trims the silence off the end of `spans`: the last ends at its last speech, and those after
/// it that are all silence are dropped.
fn trim_end(spans: &mut Vec<Span>, heard: &mut HeardFiles) {
    while let Some(span) = spans.last_mut() {
        if let Some(end) = heard.speech(span.file).last_in(span.start, span.end) {
            span.end = end;
            break;
        }
        spans.pop();
    }
}

/// Brings the first [`FADE`] samples of `part` up from nothing and the last ones down to
/// it. A part shorter than two fades has shorter ones.
fn fade(part: &mut [f32]) {
    let length = FADE.min(part.len() / 2);
    let last = part.len().saturating_sub(1);
    for n in 0..length {
        let gain = (n as f32 + 0.5) / length as f32;
        part[n] *= gain;
        part[last - n] *= gain;
    }
}

/// The samples of one file that a part covers.
struct Span {
    file: usize,
    start: usize,
    end: usize,
}

impl Span {
    /// The samples `part` covers, cut to its file. `None` for a part that cannot be used:
    /// its file is not there, a time is not a number, or nothing is left of it.
    fn of(part: &Part, files: &[&[f32]]) -> Option<Self> {
        let length = files.get(part.file)?.len();
        if part.start.is_nan() || part.end.is_nan() {
            return None;
        }
        // A number as a sample: under zero is zero, and past the end is the end.
        let sample = |seconds: f64| ((seconds * RATE as f64).round() as usize).min(length);
        let (start, end) = (sample(part.start), sample(part.end));
        (end > start).then_some(Self {
            file: part.file,
            start,
            end,
        })
    }
}

/// Which frames of each file are speech, worked out when first asked for.
struct HeardFiles<'a> {
    files: &'a [&'a [f32]],
    speech: Vec<Option<Speech>>,
}

impl<'a> HeardFiles<'a> {
    fn new(files: &'a [&'a [f32]]) -> Self {
        Self {
            files,
            speech: files.iter().map(|_| None).collect(),
        }
    }

    /// The speech frames of file `file`, which must be one of the files.
    fn speech(&mut self, file: usize) -> &Speech {
        self.speech[file].get_or_insert_with(|| Speech(Heard::of(self.files[file]).speech))
    }
}

/// For each whole frame of a file, whether it is speech.
struct Speech(Vec<bool>);

impl Speech {
    /// The frames that hold any of the samples from `start` to `end`.
    fn frames(&self, start: usize, end: usize) -> std::ops::Range<usize> {
        (start / FRAME).min(self.0.len())..end.div_ceil(FRAME).min(self.0.len())
    }

    /// Where the first speech from `start` to `end` starts, in samples.
    fn first_in(&self, start: usize, end: usize) -> Option<usize> {
        let frame = self.frames(start, end).find(|frame| self.0[*frame])?;
        Some(start.max(frame * FRAME))
    }

    /// Where the last speech from `start` to `end` ends, in samples.
    fn last_in(&self, start: usize, end: usize) -> Option<usize> {
        let frame = self.frames(start, end).rfind(|frame| self.0[*frame])?;
        Some(end.min((frame + 1) * FRAME))
    }
}

/// What is known of one file's sound. Samples after the last whole frame, less than 20 ms,
/// are not looked at.
struct Heard {
    /// For each whole frame, whether it is speech.
    speech: Vec<bool>,
    /// For each window, the share of its frames that are speech.
    shares: Vec<f64>,
    /// For each window, its score from 0.0 to 1.0: its share of speech, times how far its
    /// speech stands over the noise floor.
    scores: Vec<f64>,
    /// For each window, whether it is clipped.
    clipped: Vec<bool>,
}

impl Heard {
    fn of(samples: &[f32]) -> Self {
        // Each frame's mean square, and how many of its samples are at or near full scale.
        let mut powers = Vec::with_capacity(samples.len() / FRAME);
        let mut high = Vec::with_capacity(samples.len() / FRAME);
        for frame in samples.as_chunks::<FRAME>().0 {
            let (mut energy, mut count) = (0.0f64, 0usize);
            for sample in frame {
                // A sample that is not a number is silence.
                if sample.is_finite() {
                    energy += f64::from(*sample).powi(2);
                    count += usize::from(sample.abs() >= CLIP_LEVEL);
                }
            }
            powers.push(energy / FRAME as f64);
            high.push(count);
        }

        // The frames' levels from the quietest to the loudest, and the level a share of
        // `levels` are under.
        let mut sorted: Vec<f64> = powers.iter().copied().map(db).collect();
        sorted.sort_by(f64::total_cmp);
        let under = |levels: &[f64], share: f64| {
            let at = (share * levels.len().saturating_sub(1) as f64).round() as usize;
            levels.get(at).copied().unwrap_or(f64::NEG_INFINITY)
        };
        let floor = under(&sorted, OUTER_SHARE).max(SILENCE_DB);
        // The loud level is taken among the frames that stand over the floor, so that a
        // little speech in a long recording of a room is not lost among the room. When no
        // frame stands over the floor, it is taken among them all.
        let over_floor = sorted.partition_point(|level| *level < floor + SPEECH_OVER_FLOOR_DB);
        let loud = match &sorted[over_floor..] {
            [] => under(&sorted, 1.0 - OUTER_SHARE),
            over => under(over, 1.0 - OUTER_SHARE),
        };
        let speech_from = (floor + SPEECH_OVER_FLOOR_DB)
            .min(loud - SPEECH_NEAR_LOUD_DB)
            .max(SILENCE_DB);
        let speech: Vec<bool> = powers
            .iter()
            .map(|power| db(*power) >= speech_from)
            .collect();

        let (mut shares, mut scores, mut clipped) = (Vec::new(), Vec::new(), Vec::new());
        for at in (0..powers.len()).step_by(WINDOW) {
            let frames = at..(at + WINDOW).min(powers.len());
            let spoken = frames.clone().filter(|frame| speech[*frame]);
            let (count, energy) = spoken.fold((0usize, 0.0), |(count, energy), frame| {
                (count + 1, energy + powers[frame])
            });
            let over_floor = if count == 0 {
                0.0
            } else {
                db(energy / count as f64) - floor
            };
            let share = count as f64 / frames.len() as f64;
            shares.push(share);
            scores.push(share * (over_floor / FULL_SCORE_DB).clamp(0.0, 1.0));
            let high: usize = high[frames.clone()].iter().sum();
            clipped.push(high as f64 > MAX_CLIPPED_SHARE * (frames.len() * FRAME) as f64);
        }
        Self {
            speech,
            shares,
            scores,
            clipped,
        }
    }

    /// Whether window `window` holds enough speech to be used, and is not clipped unless
    /// clipped windows are wanted too.
    fn usable(&self, window: usize, clipped_too: bool) -> bool {
        self.shares[window] >= MIN_SPEECH_SHARE && (clipped_too || !self.clipped[window])
    }

    /// The score of the window frame `frame` is in, when the frame is speech.
    fn frame_score(&self, frame: usize) -> f64 {
        if self.speech[frame] {
            self.scores[frame / WINDOW]
        } else {
            0.0
        }
    }

    /// `frames` without the frames at its two ends that are not speech.
    fn trimmed(&self, frames: std::ops::Range<usize>) -> std::ops::Range<usize> {
        let (mut start, mut end) = (frames.start, frames.end);
        while start < end && !self.speech[start] {
            start += 1;
        }
        while end > start && !self.speech[end - 1] {
            end -= 1;
        }
        start..end
    }

    /// The stretches of this file, which is file `file`: each run of windows that can be
    /// used, from where its speech starts to where it stops.
    fn stretches(&self, file: usize, clipped_too: bool) -> Vec<Stretch> {
        let mut stretches = Vec::new();
        let mut window = 0;
        while window < self.scores.len() {
            if !self.usable(window, clipped_too) {
                window += 1;
                continue;
            }
            let first = window;
            while window < self.scores.len() && self.usable(window, clipped_too) {
                window += 1;
            }
            let score = self.scores[first..window].iter().sum::<f64>() / (window - first) as f64;
            // Out to the speech that runs on into the windows on both sides, which are not
            // half speech, and never into a clipped window that is not wanted.
            let open =
                |frame: usize| self.speech[frame] && (clipped_too || !self.clipped[frame / WINDOW]);
            let (mut start, mut end) = (first * WINDOW, (window * WINDOW).min(self.speech.len()));
            while start > 0 && open(start - 1) {
                start -= 1;
            }
            while end < self.speech.len() && open(end) {
                end += 1;
            }
            let frames = self.trimmed(start..end);
            if frames.len() >= MIN_PART_FRAMES {
                stretches.push(Stretch {
                    file,
                    frames,
                    score,
                });
            }
        }
        stretches
    }

    /// The `length` frames of `frames` that score most, the first of them when several do.
    fn clearest(&self, frames: std::ops::Range<usize>, length: usize) -> std::ops::Range<usize> {
        let mut sum: f64 = (frames.start..frames.start + length)
            .map(|frame| self.frame_score(frame))
            .sum();
        let (mut best, mut best_sum) = (frames.start, sum);
        for start in frames.start + 1..=frames.end - length {
            sum += self.frame_score(start + length - 1) - self.frame_score(start - 1);
            // More by more than the rounding of the sums.
            if sum > best_sum + 1e-9 {
                (best, best_sum) = (start, sum);
            }
        }
        best..best + length
    }
}

/// A run of speech in one file that [`pick`] may take, in frames.
struct Stretch {
    file: usize,
    frames: std::ops::Range<usize>,
    /// The mean score of its windows.
    score: f64,
}

impl Stretch {
    /// What the stretch is worth: its length, as far as it could be used, times its score.
    fn worth(&self) -> f64 {
        self.frames.len().min(MAX_REFERENCE_FRAMES) as f64 * self.score
    }
}

/// The parts [`pick`] gives, from clean windows only or from clipped ones too.
fn choose(heard: &[Heard], clipped_too: bool) -> Vec<Part> {
    let mut stretches: Vec<Stretch> = heard
        .iter()
        .enumerate()
        .flat_map(|(file, heard)| heard.stretches(file, clipped_too))
        .collect();
    // The most worth first. Stretches worth the same stay in the order of the files and of
    // time, so the answer is the same every time.
    stretches.sort_by(|a, b| b.worth().total_cmp(&a.worth()));

    let mut left = MAX_REFERENCE_FRAMES;
    let mut chosen: Vec<(usize, std::ops::Range<usize>)> = Vec::new();
    for stretch in stretches {
        if left < MIN_PART_FRAMES {
            break;
        }
        let frames = if stretch.frames.len() <= left {
            stretch.frames
        } else {
            let heard = &heard[stretch.file];
            heard.trimmed(heard.clearest(stretch.frames, left))
        };
        if frames.len() >= MIN_PART_FRAMES {
            left -= frames.len();
            chosen.push((stretch.file, frames));
        }
    }
    chosen.sort_by_key(|(file, frames)| (*file, frames.start));
    chosen
        .into_iter()
        .map(|(file, frames)| Part {
            file,
            start: (frames.start * FRAME) as f64 / RATE as f64,
            end: (frames.end * FRAME) as f64 / RATE as f64,
        })
        .collect()
}

/// A mean square as a level in dB under full scale. Nothing at all is as far under as a
/// number goes.
fn db(power: f64) -> f64 {
    10.0 * power.log10()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::REFERENCE_RATE;

    // ---- Made-up sound ------------------------------------------------------------------------

    const RATE: usize = REFERENCE_RATE as usize;

    /// The longest reference recording, in seconds. The tests that fill it are written in
    /// its terms, so they hold when it is changed.
    const MOST: f64 = MAX_REFERENCE_SECONDS;

    /// How loud the made-up speech is at its loudest, as a root mean square: about 16 dB
    /// under full scale, with no sample over 0.26.
    const SPEECH: f32 = 0.15;

    /// The hiss of a quiet room: 54 dB under full scale.
    const ROOM: f32 = 0.002;

    /// Numbers from -1.0 to 1.0 that look random and are the same on every run.
    struct Noise(u64);

    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1u64 << 23) as f32 - 1.0
        }
    }

    fn samples_in(seconds: f64) -> usize {
        (seconds * RATE as f64).round() as usize
    }

    fn silence(seconds: f64) -> Vec<f32> {
        vec![0.0; samples_in(seconds)]
    }

    /// Steady noise of this root mean square.
    fn hiss(seconds: f64, rms: f32, seed: u64) -> Vec<f32> {
        let mut noise = Noise(seed);
        // Numbers spread evenly from -1 to 1 have a root mean square of one over root three.
        (0..samples_in(seconds))
            .map(|_| noise.next() * rms * 3f32.sqrt())
            .collect()
    }

    /// Sound shaped like speech: noise that swells and sinks four times a second, between
    /// `rms` and half of it.
    fn speech(seconds: f64, rms: f32, seed: u64) -> Vec<f32> {
        hiss(seconds, rms, seed)
            .into_iter()
            .enumerate()
            .map(|(n, sample)| {
                let beat = (std::f32::consts::PI * 4.0 * n as f32 / RATE as f32)
                    .sin()
                    .abs();
                sample * (0.5 + 0.5 * beat)
            })
            .collect()
    }

    /// Speech recorded far too loud: twenty times over, and cut off at full scale.
    fn clipped_speech(seconds: f64, seed: u64) -> Vec<f32> {
        speech(seconds, SPEECH * 20.0, seed)
            .into_iter()
            .map(|sample| sample.clamp(-1.0, 1.0))
            .collect()
    }

    /// `sound` with the hiss of a room under all of it.
    fn in_a_room(sound: Vec<f32>, rms: f32) -> Vec<f32> {
        let room = hiss(sound.len() as f64 / RATE as f64, rms, 0x00C0_FFEE);
        sound.iter().zip(room).map(|(a, b)| a + b).collect()
    }

    fn seconds_of(samples: usize) -> f64 {
        samples as f64 / RATE as f64
    }

    fn rms(samples: &[i16]) -> f64 {
        let energy: f64 = samples.iter().map(|s| f64::from(*s).powi(2)).sum();
        (energy / samples.len() as f64).sqrt()
    }

    /// The highest sample of a reference recording: 1 dB under full scale, which is 29,204.
    fn full_height() -> i16 {
        (32_767.0 * 10f64.powf(-1.0 / 20.0)).round() as i16
    }

    fn height(samples: &[i16]) -> i16 {
        samples
            .iter()
            .map(|s| s.saturating_abs())
            .max()
            .unwrap_or(0)
    }

    /// Checks that `parts` are these stretches, each `(file, start, end)`, to within three
    /// hundredths of a second.
    #[track_caller]
    fn assert_parts(parts: &[Part], wanted: &[(usize, f64, f64)]) {
        assert_eq!(parts.len(), wanted.len(), "{parts:?}");
        for (part, (file, start, end)) in parts.iter().zip(wanted) {
            assert_eq!(part.file, *file, "{parts:?}");
            assert!((part.start - start).abs() <= 0.03, "{parts:?}");
            assert!((part.end - end).abs() <= 0.03, "{parts:?}");
        }
    }

    /// Checks what is true of every answer of [`pick`].
    #[track_caller]
    fn assert_sound_parts(files: &[&[f32]], parts: &[Part]) {
        let mut total = 0.0;
        for part in parts {
            let length = seconds_of(files[part.file].len());
            assert!(part.start >= 0.0 && part.end <= length, "{part:?}");
            assert!(part.end - part.start >= MIN_PART_SECONDS, "{part:?}");
            total += part.end - part.start;
        }
        assert!(total <= MAX_REFERENCE_SECONDS + 1e-9, "{total}");
        for pair in parts.windows(2) {
            // By file, then by time, and no two share any sound.
            assert!(
                pair[0].file < pair[1].file
                    || (pair[0].file == pair[1].file && pair[0].end <= pair[1].start),
                "{pair:?}"
            );
        }
    }

    // ---- The consent statement ----------------------------------------------------------------

    #[test]
    fn the_consent_statement_is_the_one_the_design_gives() {
        assert_eq!(CONSENT_VERSION, 1);
        assert_eq!(
            CONSENT_TEXT,
            "This is my voice, or I have the speaker's permission to clone it. \
             I won't use it to pretend to be someone or to deceive people."
        );
        assert_eq!(
            CONSENT_WARNING,
            "Cloning a public figure, or anyone who has not agreed, is not allowed."
        );
    }

    #[test]
    fn the_numbers_are_the_ones_that_were_decided() {
        // The two lengths of a reference are from the check of cloning on the real engine
        // (design 5.1); the rest are the design's (6.4).
        assert_eq!(MAX_REFERENCE_SECONDS, 15.0);
        assert_eq!(MIN_REFERENCE_SECONDS, 5.0);
        assert_eq!(MIN_SPEECH_SECONDS, 10.0);
        assert_eq!(GAP_SECONDS, 0.2);
        assert_eq!(MIN_PART_SECONDS, 1.0);
        assert_eq!(MAX_PARTS, 15);
    }

    // ---- peaks --------------------------------------------------------------------------------

    #[test]
    fn peaks_gives_the_largest_sample_of_each_slice_whatever_its_sign() {
        assert_eq!(peaks(&[0.1, -0.5, 0.25, 0.75], 2), [0.5, 0.75]);
        assert_eq!(peaks(&[0.1, -0.5, 0.25, 0.75], 1), [0.75]);
        assert_eq!(peaks(&[0.1, -0.5, 0.25, 0.75], 4), [0.1, 0.5, 0.25, 0.75]);
        // Slices that cannot all be the same size: every sample is in one of them.
        assert_eq!(
            peaks(&[0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7], 3),
            [0.2, 0.4, 0.7]
        );
        // A whole sound: a point for each tenth of a second.
        let sound = [silence(0.1), hiss(0.1, 0.1, 7), silence(0.1)].concat();
        let shape = peaks(&sound, 3);
        assert_eq!(shape[0], 0.0);
        assert!((0.15..0.18).contains(&shape[1]), "{shape:?}");
        assert_eq!(shape[2], 0.0);
    }

    #[test]
    fn peaks_of_nothing_or_into_no_points_is_empty() {
        assert_eq!(peaks(&[], 100), Vec::<f32>::new());
        assert_eq!(peaks(&[0.5, 0.25], 0), Vec::<f32>::new());
        assert_eq!(peaks(&[], 0), Vec::<f32>::new());
    }

    #[test]
    fn peaks_of_fewer_samples_than_points_shows_each_sample_where_it_is() {
        assert_eq!(peaks(&[0.2, -0.4], 5), [0.2, 0.2, 0.2, 0.4, 0.4]);
        assert_eq!(peaks(&[0.3], 3), [0.3, 0.3, 0.3]);
    }

    #[test]
    fn peaks_are_never_under_zero_or_over_one_or_not_a_number() {
        let wild = [
            2.5,
            -7.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            0.5,
            f32::NAN,
            f32::NAN,
        ];
        // What is too loud is full scale, and what is not a number is silence.
        assert_eq!(peaks(&wild, 4), [1.0, 0.0, 0.5, 0.0]);
        assert_eq!(peaks(&wild, 2), [1.0, 0.5]);
    }

    #[test]
    fn peaks_gives_no_more_points_than_the_most_it_may() {
        // The number the doc comment of `peaks` gives.
        assert_eq!(MAX_PEAK_POINTS, 8_192);
        assert_eq!(peaks(&[0.5; 10], usize::MAX), vec![0.5; MAX_PEAK_POINTS]);
        let long = vec![0.25; 3 * MAX_PEAK_POINTS];
        assert_eq!(peaks(&long, MAX_PEAK_POINTS + 1).len(), MAX_PEAK_POINTS);
        assert_eq!(peaks(&long, MAX_PEAK_POINTS).len(), MAX_PEAK_POINTS);
        assert_eq!(peaks(&long, 1_000), vec![0.25; 1_000]);
    }

    // ---- speech_seconds -----------------------------------------------------------------------

    #[test]
    fn silence_and_sound_too_quiet_to_be_speech_hold_no_speech() {
        assert_eq!(speech_seconds(&[]), 0.0);
        assert_eq!(speech_seconds(&silence(5.0)), 0.0);
        // Less than one frame.
        assert_eq!(speech_seconds(&hiss(0.01, SPEECH, 1)), 0.0);
        // 66 dB under full scale.
        assert_eq!(speech_seconds(&hiss(5.0, 0.0005, 1)), 0.0);
    }

    #[test]
    fn speech_between_pauses_is_counted_and_the_pauses_are_not() {
        let sound = in_a_room(
            [
                silence(1.0),
                speech(2.0, SPEECH, 1),
                silence(1.5),
                speech(2.0, SPEECH, 2),
                silence(0.5),
                speech(2.0, SPEECH, 3),
                silence(1.0),
            ]
            .concat(),
            ROOM,
        );
        let seconds = speech_seconds(&sound);
        assert!((5.95..=6.05).contains(&seconds), "{seconds}");

        // The same with pauses that are nothing at all, as a noise gate leaves them.
        let sound = [
            silence(1.0),
            speech(2.0, SPEECH, 1),
            silence(1.5),
            speech(2.0, SPEECH, 2),
            silence(0.5),
            speech(2.0, SPEECH, 3),
            silence(1.0),
        ]
        .concat();
        let seconds = speech_seconds(&sound);
        assert!((5.95..=6.05).contains(&seconds), "{seconds}");
    }

    #[test]
    fn speech_with_no_pause_in_it_is_all_counted() {
        let seconds = speech_seconds(&speech(5.0, SPEECH, 4));
        assert!((4.95..=5.0).contains(&seconds), "{seconds}");
        // Quiet and loud recordings alike.
        for rms in [0.01, 0.05, 0.3] {
            let sound = in_a_room([speech(3.0, rms, 5), silence(1.0)].concat(), rms / 100.0);
            let seconds = speech_seconds(&sound);
            assert!((2.95..=3.05).contains(&seconds), "{rms}: {seconds}");
        }
    }

    #[test]
    fn speech_in_a_noisy_room_is_told_from_the_noise() {
        // The room is only 20 dB under the speech.
        let sound = in_a_room(
            [silence(2.0), speech(3.0, SPEECH, 6), silence(2.0)].concat(),
            SPEECH / 10.0,
        );
        let seconds = speech_seconds(&sound);
        assert!((2.9..=3.1).contains(&seconds), "{seconds}");
    }

    #[test]
    fn a_little_speech_in_a_long_recording_of_a_room_is_told_from_the_room() {
        // Two seconds of speech in a minute of a room that is 46 dB under full scale: the
        // loudest twentieth of the minute is still the room.
        let sound = in_a_room(
            [silence(29.0), speech(2.0, SPEECH, 8), silence(29.0)].concat(),
            0.005,
        );
        let seconds = speech_seconds(&sound);
        assert!((1.95..=2.1).contains(&seconds), "{seconds}");
        assert_parts(&pick(&[sound.as_slice()]), &[(0, 29.0, 31.0)]);
    }

    #[test]
    fn samples_that_are_not_numbers_are_not_speech_and_do_no_harm() {
        assert_eq!(speech_seconds(&[f32::NAN; 2 * RATE]), 0.0);
        assert_eq!(speech_seconds(&[f32::INFINITY; 2 * RATE]), 0.0);
        let mut sound = [speech(2.0, SPEECH, 7), silence(1.0)].concat();
        sound[500] = f32::NAN;
        sound[30_000] = f32::NEG_INFINITY;
        let seconds = speech_seconds(&sound);
        assert!((1.9..=2.05).contains(&seconds), "{seconds}");
    }

    // ---- pick ---------------------------------------------------------------------------------

    #[test]
    fn pick_takes_the_clean_speech_and_not_the_clipped_speech_or_the_silence() {
        let pieces = [
            silence(1.0),
            speech(3.0, SPEECH, 1),
            silence(1.0),
            clipped_speech(3.0, 2),
            silence(1.0),
            speech(4.0, SPEECH, 3),
            silence(1.0),
        ];
        // In a quiet room, and with pauses that are nothing at all.
        for sound in [in_a_room(pieces.concat(), ROOM), pieces.concat()] {
            let files = [sound.as_slice()];
            let parts = pick(&files);
            assert_parts(&parts, &[(0, 1.0, 4.0), (0, 9.0, 13.0)]);
            assert_sound_parts(&files, &parts);
        }
    }

    #[test]
    fn pick_takes_no_more_than_the_longest_reference_from_one_long_stretch() {
        let sound = speech(3.0 * MOST, SPEECH, 1);
        let files = [sound.as_slice()];
        let parts = pick(&files);
        assert_sound_parts(&files, &parts);
        assert_eq!(parts.len(), 1, "{parts:?}");
        let length = parts[0].end - parts[0].start;
        assert!((length - MOST).abs() < 1e-9, "{parts:?}");
    }

    #[test]
    fn pick_takes_the_clearest_run_of_a_stretch_that_is_too_long() {
        // No pause here is long enough to end the stretch. The first eight seconds are
        // broken speech, three tenths of a second on and two off. The rest is whole, and
        // two seconds longer than the longest reference.
        let mut pieces = Vec::new();
        for seed in 0..16 {
            pieces.push(speech(0.3, SPEECH, seed + 1));
            pieces.push(silence(0.2));
        }
        pieces.push(speech(MOST + 2.0, SPEECH, 99));
        let sound = in_a_room(pieces.concat(), ROOM);
        let files = [sound.as_slice()];
        let parts = pick(&files);
        assert_sound_parts(&files, &parts);
        // As much of the whole speech as fits, from where it starts.
        assert_parts(&parts, &[(0, 8.0, 8.0 + MOST)]);
    }

    #[test]
    fn pick_prefers_one_long_stretch_to_many_short_ones() {
        // Ten stretches of two seconds, then one that is two seconds short of the longest
        // reference.
        let mut pieces = vec![silence(1.0)];
        for seed in 0..10 {
            pieces.push(speech(2.0, SPEECH, 10 + seed));
            pieces.push(silence(1.0));
        }
        pieces.push(speech(MOST - 2.0, SPEECH, 99));
        pieces.push(silence(1.0));
        let sound = in_a_room(pieces.concat(), ROOM);
        let files = [sound.as_slice()];
        let parts = pick(&files);
        assert_sound_parts(&files, &parts);
        // The long one whole, and one short one to fill up: two parts, not ten.
        assert_eq!(parts.len(), 2, "{parts:?}");
        assert_parts(&parts[1..], &[(0, 31.0, 31.0 + MOST - 2.0)]);
        assert!((parts[0].end - parts[0].start - 2.0).abs() <= 0.03);
    }

    #[test]
    fn pick_prefers_clear_speech_to_speech_in_a_noisy_room() {
        // Three quarters of the longest reference in a noisy room, and as much in a quiet
        // one.
        let each = 0.75 * MOST;
        let noisy = in_a_room(
            [silence(2.0), speech(each, SPEECH, 1), silence(2.0)].concat(),
            SPEECH / 8.0,
        );
        let quiet = in_a_room(
            [silence(2.0), speech(each, SPEECH, 2), silence(2.0)].concat(),
            ROOM,
        );
        let files = [noisy.as_slice(), quiet.as_slice()];
        let parts = pick(&files);
        assert_sound_parts(&files, &parts);
        assert_eq!(parts.len(), 2, "{parts:?}");
        // All of the quiet room's, and the last quarter from the noisy room to fill up.
        assert_parts(&parts[1..], &[(1, 2.0, 2.0 + each)]);
        assert_eq!(parts[0].file, 0);
        let length = parts[0].end - parts[0].start;
        assert!((length - 0.25 * MOST).abs() <= 0.03, "{parts:?}");
        assert!(
            parts[0].start >= 1.97 && parts[0].end <= 2.03 + each,
            "{parts:?}"
        );
    }

    #[test]
    fn pick_takes_parts_from_several_files_in_the_order_of_the_files_and_of_time() {
        // Three stretches, eight and a half seconds in all: less than a reference may be.
        let first = in_a_room(
            [silence(1.0), speech(3.0, SPEECH, 1), silence(1.0)].concat(),
            ROOM,
        );
        let second = in_a_room(
            [
                silence(0.5),
                speech(2.5, SPEECH, 2),
                silence(2.5),
                speech(3.0, SPEECH, 3),
                silence(1.0),
            ]
            .concat(),
            ROOM,
        );
        let none = silence(3.0);
        let files = [first.as_slice(), none.as_slice(), second.as_slice()];
        let parts = pick(&files);
        assert_parts(&parts, &[(0, 1.0, 4.0), (2, 0.5, 3.0), (2, 5.5, 8.5)]);
        assert_sound_parts(&files, &parts);
    }

    #[test]
    fn pick_gives_what_speech_there_is_when_there_is_less_than_enough() {
        let sound = in_a_room(
            [silence(1.0), speech(3.0, SPEECH, 1), silence(1.0)].concat(),
            ROOM,
        );
        // Less than the screen asks for, and less than a voice can be made from: it is the
        // app's commands that say so.
        assert!(speech_seconds(&sound) < MIN_SPEECH_SECONDS);
        assert!(speech_seconds(&sound) < MIN_REFERENCE_SECONDS);
        assert_parts(&pick(&[sound.as_slice()]), &[(0, 1.0, 4.0)]);
    }

    #[test]
    fn pick_gives_clipped_speech_only_when_there_is_no_other() {
        let sound = [silence(1.0), clipped_speech(3.0, 1), silence(1.0)].concat();
        assert_parts(&pick(&[sound.as_slice()]), &[(0, 1.0, 4.0)]);
        // One second and a half of clean speech is enough to leave the clipped speech out.
        let sound = [sound, speech(1.5, SPEECH, 2), silence(1.0)].concat();
        assert_parts(&pick(&[sound.as_slice()]), &[(0, 5.0, 6.5)]);
    }

    #[test]
    fn pick_still_sees_clipping_in_a_file_that_was_brought_to_another_rate() {
        // A WAV file at 44.1 kHz: clean speech, a pause, and speech cut off at full scale.
        let rate = 44_100.0 / RATE as f64;
        let sound = [
            speech(3.0 * rate, SPEECH, 1),
            silence(1.0 * rate),
            clipped_speech(3.0 * rate, 2),
        ]
        .concat();
        let file = crate::wav::write(&crate::wav::Pcm {
            rate: 44_100,
            samples: sound.iter().map(|s| (s * 32_767.0) as i16).collect(),
        });
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("mine.wav");
        std::fs::write(&path, file).unwrap();
        let read = crate::decode::decode_file(&path).unwrap();
        assert!((read.seconds - 7.0).abs() < 0.01, "{}", read.seconds);
        assert_parts(&pick(&[read.samples.as_slice()]), &[(0, 0.0, 3.0)]);
    }

    #[test]
    fn pick_leaves_out_a_clipped_stretch_in_the_middle_of_speech() {
        // Ten seconds of speech, shouted from the fourth second to the sixth.
        let mut sound = speech(10.0, SPEECH, 1);
        for sample in &mut sound[4 * RATE..6 * RATE] {
            *sample = (*sample * 20.0).clamp(-1.0, 1.0);
        }
        let sound = in_a_room([silence(1.0), sound, silence(1.0)].concat(), ROOM);
        let files = [sound.as_slice()];
        let parts = pick(&files);
        assert_parts(&parts, &[(0, 1.0, 5.0), (0, 7.0, 11.0)]);
        assert_sound_parts(&files, &parts);
    }

    #[test]
    fn pick_gives_no_part_shorter_than_one_second() {
        // Speech in bits of six tenths of a second.
        let mut pieces = vec![silence(1.0)];
        for seed in 0..8 {
            pieces.push(speech(0.6, SPEECH, seed + 1));
            pieces.push(silence(1.0));
        }
        let sound = in_a_room(pieces.concat(), ROOM);
        assert!(speech_seconds(&sound) > 4.0);
        assert_eq!(pick(&[sound.as_slice()]), []);
        // One bit of exactly a second is given.
        let sound = [silence(1.0), speech(1.0, SPEECH, 1), silence(1.0)].concat();
        assert_parts(&pick(&[sound.as_slice()]), &[(0, 1.0, 2.0)]);
    }

    #[test]
    fn pick_gives_nothing_when_there_is_no_speech() {
        assert_eq!(pick(&[]), []);
        assert_eq!(pick(&[&[]]), []);
        assert_eq!(pick(&[&[], silence(10.0).as_slice()]), []);
        assert_eq!(pick(&[hiss(10.0, 0.0005, 1).as_slice()]), []);
        assert_eq!(pick(&[speech(0.5, SPEECH, 1).as_slice()]), []);
        assert_eq!(pick(&[[f32::NAN; 2 * RATE].as_slice()]), []);
    }

    #[test]
    fn pick_keeps_its_promises_on_any_sound() {
        // Three files of speech, pauses and clipped speech of made-up lengths.
        let mut seed = Noise(0x5EED);
        let mut files = Vec::new();
        for file in 0..3 {
            let mut pieces = Vec::new();
            for piece in 0..14u64 {
                let seconds = f64::from(seed.next().abs()) * 4.0 + 0.1;
                pieces.push(match (seed.next().abs() * 4.0) as u32 {
                    0 => silence(seconds),
                    1 => clipped_speech(seconds, piece + 1),
                    _ => speech(seconds, SPEECH, file * 100 + piece + 1),
                });
            }
            let sound = pieces.concat();
            files.push(if file == 1 {
                sound
            } else {
                in_a_room(sound, ROOM)
            });
        }
        // Samples that are not numbers, here and there.
        for n in (0..files[2].len()).step_by(7_919) {
            files[2][n] = f32::NAN;
        }
        let files: Vec<&[f32]> = files.iter().map(Vec::as_slice).collect();
        let parts = pick(&files);
        assert_sound_parts(&files, &parts);
        let total: f64 = parts.iter().map(|part| part.end - part.start).sum();
        assert!(total > MOST - 1.0, "{total}");
        // Each file alone, and the same answer each time.
        for file in &files {
            assert_sound_parts(&[file], &pick(&[file]));
        }
        assert_eq!(pick(&files), parts);
    }

    // ---- build --------------------------------------------------------------------------------

    /// A part of file 0.
    fn part(start: f64, end: f64) -> Part {
        Part {
            file: 0,
            start,
            end,
        }
    }

    #[test]
    fn build_of_no_parts_is_empty() {
        let sound = speech(3.0, SPEECH, 1);
        assert_eq!(build(&[sound.as_slice()], &[]), Vec::<i16>::new());
        assert_eq!(build(&[], &[]), Vec::<i16>::new());
        assert_eq!(build(&[], &[part(0.0, 1.0)]), Vec::<i16>::new());
    }

    #[test]
    fn build_gives_one_part_as_it_is_with_its_loudest_sample_one_db_under_full_scale() {
        for rms in [0.01, SPEECH, 0.5] {
            let sound = speech(3.0, rms, 1);
            let built = build(&[sound.as_slice()], &[part(0.5, 2.5)]);
            assert_eq!(built.len(), 2 * RATE, "{rms}");
            assert_eq!(height(&built), full_height(), "{rms}");
            // The same sound, only louder or quieter: where the first is high, so is the
            // second.
            let scale = f32::from(height(&built))
                / sound[samples_in(0.5)..samples_in(2.5)]
                    .iter()
                    .fold(0f32, |most, s| most.max(s.abs()));
            for n in (RATE / 20..2 * RATE - RATE / 20).step_by(997) {
                let wanted = sound[samples_in(0.5) + n] * scale;
                assert!((f32::from(built[n]) - wanted).abs() <= 1.0, "{rms} {n}");
            }
        }
    }

    #[test]
    fn build_never_clips() {
        // Sound that is at full scale already.
        let sound = clipped_speech(3.0, 1);
        let built = build(&[sound.as_slice()], &[part(0.0, 3.0)]);
        assert_eq!(height(&built), full_height());
        assert_eq!(full_height(), 29_204);
        // The height in the code is the 1 dB the design asks for.
        assert!((f64::from(PEAK) - 10f64.powf(-1.0 / 20.0)).abs() < 1e-7);
    }

    #[test]
    fn build_joins_parts_in_the_order_given_with_a_gap_of_silence_between() {
        let quiet = speech(3.0, 0.02, 1);
        let loud = speech(3.0, 0.2, 2);
        let files = [quiet.as_slice(), loud.as_slice()];
        let parts = [
            Part {
                file: 1,
                start: 0.5,
                end: 1.5,
            },
            Part {
                file: 0,
                start: 1.0,
                end: 2.5,
            },
        ];
        let built = build(&files, &parts);
        let gap = samples_in(GAP_SECONDS);
        assert_eq!(built.len(), RATE + gap + RATE * 3 / 2);
        assert!(built[RATE..RATE + gap].iter().all(|s| *s == 0));
        // The loud file's part is first, as it was given, and is ten times the other.
        let ratio = rms(&built[..RATE]) / rms(&built[RATE + gap..]);
        assert!((9.0..11.0).contains(&ratio), "{ratio}");
    }

    #[test]
    fn build_fades_each_part_in_and_out_so_that_a_join_does_not_click() {
        let sound = speech(5.0, SPEECH, 1);
        let files = [sound.as_slice()];
        let built = build(&files, &[part(0.5, 1.5), part(3.0, 4.0)]);
        let gap = samples_in(GAP_SECONDS);
        // The first and last sample of each part are next to nothing, and five thousandths
        // of a second in the sound is whole.
        for edge in [0, RATE - 1, RATE + gap, 2 * RATE + gap - 1] {
            assert!(built[edge].abs() < 200, "{edge}: {}", built[edge]);
        }
        let fade = RATE * 5 / 1_000;
        let middle = rms(&built[RATE / 4..RATE * 3 / 4]);
        for start in [0, RATE - fade, RATE + gap, 2 * RATE + gap - fade] {
            let edge = rms(&built[start..start + fade]);
            assert!(edge < middle * 0.85, "{start}: {edge} {middle}");
            assert!(edge > middle * 0.2, "{start}: {edge} {middle}");
        }
    }

    #[test]
    fn build_trims_the_silence_at_both_ends() {
        let sound = in_a_room(
            [silence(1.0), speech(2.0, SPEECH, 1), silence(1.5)].concat(),
            ROOM,
        );
        let files = [sound.as_slice()];
        let built = build(&files, &[part(0.0, 4.5)]);
        assert!(built.len().abs_diff(2 * RATE) <= 960, "{}", built.len());
        // It is the speech that is left: the same as asking for the speech alone.
        assert_eq!(built, build(&files, &[part(1.0, 3.0)]));

        // Silence between two stretches of speech in one part is kept: only the ends go.
        let sound = [
            silence(1.0),
            speech(1.0, SPEECH, 1),
            silence(1.0),
            speech(1.0, SPEECH, 2),
            silence(1.0),
        ]
        .concat();
        let built = build(&[sound.as_slice()], &[part(0.0, 5.0)]);
        assert_eq!(built.len(), 3 * RATE);
    }

    #[test]
    fn build_drops_parts_of_silence_from_the_ends_and_gives_nothing_for_silence_alone() {
        let sound = in_a_room(
            [
                silence(2.0),
                speech(2.0, SPEECH, 1),
                silence(2.0),
                speech(2.0, SPEECH, 2),
                silence(2.0),
            ]
            .concat(),
            ROOM,
        );
        let files = [sound.as_slice()];
        // A part of the first pause, the two stretches of speech, a part of the last pause.
        let with_pauses = [
            part(0.5, 1.5),
            part(2.0, 4.0),
            part(6.0, 8.0),
            part(8.5, 9.5),
        ];
        let built = build(&files, &with_pauses);
        assert_eq!(built.len(), 2 * RATE + samples_in(GAP_SECONDS) + 2 * RATE);
        assert_eq!(built, build(&files, &[part(2.0, 4.0), part(6.0, 8.0)]));
        // A part of a pause between two parts of speech stays where it was put.
        let around = [part(2.0, 4.0), part(4.5, 5.5), part(6.0, 8.0)];
        assert_eq!(
            build(&files, &around).len(),
            5 * RATE + 2 * samples_in(GAP_SECONDS)
        );
        // Nothing but pauses.
        assert_eq!(build(&files, &[part(0.5, 1.5), part(8.5, 9.5)]), []);
        assert_eq!(build(&[silence(5.0).as_slice()], &[part(1.0, 4.0)]), []);
    }

    #[test]
    fn build_is_never_longer_than_the_longest_reference_and_its_gaps() {
        // Speech three times as long as the longest reference.
        let sound = speech(3.0 * MOST, SPEECH, 1);
        let files = [sound.as_slice()];
        let gap = samples_in(GAP_SECONDS);
        // All of it as one part: as much of its start as the longest reference.
        let built = build(&files, &[part(0.0, 3.0 * MOST)]);
        assert_eq!(built.len(), samples_in(MOST));
        // Three quarters of the longest and as much again: the second part is cut at a
        // quarter.
        let two = [part(0.0, 0.75 * MOST), part(1.5 * MOST, 2.25 * MOST)];
        let built = build(&files, &two);
        assert_eq!(built.len(), samples_in(MOST) + gap);
        // A third part has no room left.
        let three = [two[0], two[1], part(2.5 * MOST, 2.75 * MOST)];
        assert_eq!(build(&files, &three), built);
        // Twice as many parts of half a second as a reference may have: the first of them
        // are used, as many as it may have.
        let many: Vec<Part> = (0..2 * MAX_PARTS)
            .map(|n| part(n as f64, n as f64 + 0.5))
            .collect();
        assert_eq!(
            build(&files, &many).len(),
            MAX_PARTS * (RATE / 2) + (MAX_PARTS - 1) * gap
        );
    }

    #[test]
    fn build_skips_a_part_it_cannot_use_and_cuts_one_that_runs_out_of_its_file() {
        let sound = speech(4.0, SPEECH, 1);
        let other = speech(2.0, SPEECH, 2);
        let files = [sound.as_slice(), other.as_slice()];
        let good = [part(1.0, 3.0)];
        let wanted = build(&files, &good);
        assert_eq!(wanted.len(), 2 * RATE);
        for bad in [
            // A file that is not there.
            Part {
                file: 2,
                start: 0.0,
                end: 1.0,
            },
            Part {
                file: usize::MAX,
                start: 0.0,
                end: 1.0,
            },
            // No length, or less than none.
            part(2.0, 2.0),
            part(3.0, 1.0),
            // Not numbers.
            part(f64::NAN, 2.0),
            part(1.0, f64::NAN),
            // All of it outside the file.
            part(4.0, 9.0),
            part(100.0, 200.0),
            part(-5.0, -1.0),
            part(f64::INFINITY, f64::INFINITY),
            part(f64::NEG_INFINITY, 0.0),
        ] {
            assert_eq!(build(&files, &[bad]), [], "{bad:?}");
            assert_eq!(build(&files, &[bad, good[0], bad]), wanted, "{bad:?}");
        }
        // A part that starts before its file or ends after it is cut to the file.
        assert_eq!(
            build(&files, &[part(-3.0, 2.0)]),
            build(&files, &[part(0.0, 2.0)])
        );
        assert_eq!(
            build(&files, &[part(3.0, 1e300)]),
            build(&files, &[part(3.0, 4.0)])
        );
        assert_eq!(
            build(&files, &[part(f64::NEG_INFINITY, f64::INFINITY)]),
            build(&files, &[part(0.0, 4.0)])
        );
    }

    #[test]
    fn build_turns_samples_that_are_not_numbers_into_silence() {
        let mut sound = speech(3.0, SPEECH, 1);
        let clean = build(&[sound.as_slice()], &[part(0.0, 3.0)]);
        sound[RATE] = f32::NAN;
        sound[RATE + 1] = f32::INFINITY;
        let built = build(&[sound.as_slice()], &[part(0.0, 3.0)]);
        assert_eq!(built.len(), clean.len());
        assert_eq!(built[RATE], 0);
        assert_eq!(built[RATE + 1], 0);
        assert_eq!(built[RATE + 2], clean[RATE + 2]);
        assert_eq!(height(&built), full_height());
    }

    #[test]
    fn build_makes_what_pick_chose_into_one_recording() {
        let sound = in_a_room(
            [
                silence(1.0),
                speech(3.0, SPEECH, 1),
                silence(1.0),
                clipped_speech(3.0, 2),
                silence(1.0),
                speech(4.0, SPEECH, 3),
                silence(1.0),
            ]
            .concat(),
            ROOM,
        );
        let files = [sound.as_slice()];
        let built = build(&files, &pick(&files));
        assert_eq!(built.len(), 3 * RATE + samples_in(GAP_SECONDS) + 4 * RATE);
        assert_eq!(height(&built), full_height());
    }

    /// 0.3.0 (Task RW3, R3-03): what *Choose the clip* counts is what the reference keeps:
    /// the parts with the silence at its two ends trimmed as [`build`] trims it, without the
    /// gaps between them.
    #[test]
    fn kept_seconds_are_the_parts_once_the_silence_at_the_ends_is_trimmed() {
        let sound = in_a_room(
            [
                silence(1.0),
                speech(2.0, SPEECH, 1),
                silence(1.0),
                speech(2.0, SPEECH, 2),
                silence(1.0),
            ]
            .concat(),
            ROOM,
        );
        let files = [sound.as_slice()];
        // Picked with 0.6 s of the room before the first word and 0.4 s after the last:
        // 5.0 s picked, 4.0 s kept.
        let roomy = [part(0.4, 3.0), part(4.0, 6.4)];
        assert!((kept_seconds(&files, &roomy) - 4.0).abs() < 0.03);
        // The silence between two stretches of speech in one part is kept.
        assert!((kept_seconds(&files, &[part(0.0, 7.0)]) - 5.0).abs() < 0.03);
        // Parts of silence alone, and no parts, keep nothing.
        assert_eq!(kept_seconds(&files, &[part(0.1, 0.9), part(6.1, 6.9)]), 0.0);
        assert_eq!(kept_seconds(&files, &[]), 0.0);
        // It is what the reference holds, without its gaps.
        for parts in [
            &roomy[..],
            &[part(0.0, 7.0)],
            &[part(0.2, 2.0), part(2.5, 3.5), part(4.2, 6.8)],
        ] {
            let gaps = samples_in(GAP_SECONDS) * (parts.len() - 1);
            let built = build(&files, parts).len() - gaps;
            assert_eq!(samples_in(kept_seconds(&files, parts)), built);
        }
    }
}
