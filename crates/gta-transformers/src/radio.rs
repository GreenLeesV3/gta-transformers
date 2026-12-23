//! Plays his spoken lines: one at a time, on a sound channel of our own, from a thread of its own. Windows' own waveOut, so nothing has to be added.
use std::path::Path;
#[cfg(feature = "asi")]
use std::path::PathBuf;

pub const RATE: u32 = 48_000;
/// A line that is cut off fades this long (samples: 40 ms).
const FADE: f32 = 0.04 * RATE as f32;

/// What the thread is told, and what is heard of it.
pub trait Speaker {
    /// Now, instead of whatever is being said.
    fn play(&mut self, file: &Path);
    fn stop(&mut self);
    /// False: nothing can be heard, so nothing may be silenced for it either.
    fn works(&self) -> bool;
    /// For the log.
    fn notes(&mut self) -> Vec<String> { vec![] }
}

/// The samples of a WAV file: one channel, 48,000 a second, 16 bits. Anything else is refused.
pub fn samples(file: &[u8]) -> Result<Vec<i16>, String> {
    if file.len() < 12 || &file[..4] != b"RIFF" || &file[8..12] != b"WAVE" { return Err("no WAV file".into()) }
    let u16_at = |k: usize| u16::from_le_bytes([file[k], file[k + 1]]);
    let u32_at = |k: usize| u32::from_le_bytes([file[k], file[k + 1], file[k + 2], file[k + 3]]);
    let (mut at, mut right) = (12, false);
    while at + 8 <= file.len() {
        let (name, size) = (&file[at..at + 4], u32_at(at + 4) as usize);
        let from = at + 8;
        let to = from.saturating_add(size).min(file.len());
        if name == b"fmt " && to - from >= 16 {
            right = u16_at(from) == 1 && u16_at(from + 2) == 1 && u32_at(from + 4) == RATE && u16_at(from + 14) == 16;
            if !right { return Err(format!("not mono, 48 kHz, 16 bits: {} channels, {} Hz, {} bits", u16_at(from + 2), u32_at(from + 4), u16_at(from + 14))) }
        } else if name == b"data" {
            if !right { return Err("its format is missing".into()) }
            return Ok(file[from..to].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect());
        }
        // Parts begin at even places.
        at = from.saturating_add(size).saturating_add(size & 1);
    }
    Err("no sound in it".into())
}
/// The line being said, and the one that cuts it off.
#[derive(Default)]
pub struct Deck { line: Vec<i16>, at: usize, next: Option<Vec<i16>>, fade: Option<f32> }
impl Deck {
    pub fn play(&mut self, line: Vec<i16>) {
        if self.busy() { self.next = Some(line); self.fade.get_or_insert(FADE); } else { *self = Self { line, ..Default::default() } }
    }
    pub fn stop(&mut self) { if self.busy() { self.next = None; self.fade.get_or_insert(FADE); } }
    pub fn busy(&self) -> bool { self.at < self.line.len() }
    pub fn fill(&mut self, out: &mut [i16], volume: f32) {
        for o in out {
            if self.fade.is_some_and(|f| f <= 0.) || !self.busy() { *self = Self { line: self.next.take().unwrap_or_default(), ..Default::default() } }
            let Some(s) = self.line.get(self.at) else { *o = 0; continue };
            self.at += 1;
            let gain = self.fade.as_mut().map_or(1., |f| { *f -= 1.; (*f / FADE).max(0.) });
            *o = (f32::from(*s) * volume * gain) as i16;
        }
    }
}

#[cfg(feature = "asi")]
pub use device::Radio;
#[cfg(feature = "asi")]
mod device {
    use super::{Deck, Path, PathBuf, RATE, Speaker, samples};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    #[repr(C, packed)]
    struct Format { tag: u16, channels: u16, rate: u32, bytes: u32, align: u16, bits: u16, extra: u16 }
    #[repr(C)]
    struct Header { data: *mut i16, size: u32, recorded: u32, user: usize, flags: u32, loops: u32, next: *mut c_void, reserved: usize }
    #[link(name = "winmm")]
    unsafe extern "system" {
        fn waveOutOpen(out: *mut *mut c_void, device: u32, format: *const Format, callback: usize, instance: usize, flags: u32) -> u32;
        fn waveOutPrepareHeader(device: *mut c_void, header: *mut Header, size: u32) -> u32;
        fn waveOutUnprepareHeader(device: *mut c_void, header: *mut Header, size: u32) -> u32;
        fn waveOutWrite(device: *mut c_void, header: *mut Header, size: u32) -> u32;
        fn waveOutReset(device: *mut c_void) -> u32;
        fn waveOutClose(device: *mut c_void) -> u32;
    }
    const DONE: u32 = 1;
    const HEADER: u32 = size_of::<Header>() as u32;
    /// Four pieces of 20 ms are on their way at any time.
    const PIECE: usize = RATE as usize / 50;
    /// The windows of a device: what Windows reads from stays where it is until it is closed.
    struct Device { handle: *mut c_void, headers: Box<[Header; 4]>, _pieces: Box<[[i16; PIECE]; 4]> }
    impl Device {
        fn open() -> Result<Self, u32> {
            let format = Format { tag: 1, channels: 1, rate: RATE, bytes: RATE * 2, align: 2, bits: 16, extra: 0 };
            let mut handle = std::ptr::null_mut();
            // The one the user has chosen in Windows; no callback.
            let code = unsafe { waveOutOpen(&mut handle, u32::MAX, &format, 0, 0, 0) };
            if code != 0 { return Err(code) }
            let mut pieces = Box::new([[0i16; PIECE]; 4]);
            let start = pieces.as_mut_ptr();
            let headers = Box::new(std::array::from_fn(|k| Header { data: unsafe { start.add(k) }.cast(), size: PIECE as u32 * 2, recorded: 0, user: 0, flags: 0, loops: 0, next: std::ptr::null_mut(), reserved: 0 }));
            let mut me = Self { handle, headers, _pieces: pieces };
            for h in me.headers.iter_mut() {
                let code = unsafe { waveOutPrepareHeader(handle, h, HEADER) };
                if code != 0 { return Err(code) }
                h.flags |= DONE;
            }
            Ok(me)
        }
        fn feed(&mut self, deck: &mut Deck, volume: f32) -> Result<(), u32> {
            for h in self.headers.iter_mut() {
                // Windows writes this from another thread.
                if unsafe { std::ptr::read_volatile(&h.flags) } & DONE == 0 { continue }
                deck.fill(unsafe { std::slice::from_raw_parts_mut(h.data, PIECE) }, volume);
                h.flags &= !DONE;
                let code = unsafe { waveOutWrite(self.handle, h, HEADER) };
                if code != 0 { h.flags |= DONE; return Err(code) }
            }
            Ok(())
        }
    }
    impl Drop for Device {
        fn drop(&mut self) {
            unsafe {
                waveOutReset(self.handle);
                for h in self.headers.iter_mut() { waveOutUnprepareHeader(self.handle, h, HEADER); }
                waveOutClose(self.handle);
            }
        }
    }
    pub struct Radio { orders: Sender<Option<PathBuf>>, notes: Receiver<String>, works: Arc<AtomicBool> }
    impl Radio {
        pub fn new(volume: f32) -> Self {
            let (orders, heard) = channel();
            let (say, notes) = channel();
            let works = Arc::new(AtomicBool::new(true));
            let mine = works.clone();
            let started = std::thread::Builder::new().name("radio voice".into()).spawn(move || run(&heard, &say, &mine, volume)).is_ok();
            works.store(started, Relaxed);
            Self { orders, notes, works }
        }
    }
    impl Speaker for Radio {
        fn play(&mut self, file: &Path) { if self.orders.send(Some(file.into())).is_err() { self.works.store(false, Relaxed) } }
        fn stop(&mut self) { let _ = self.orders.send(None); }
        fn works(&self) -> bool { self.works.load(Relaxed) }
        fn notes(&mut self) -> Vec<String> { self.notes.try_iter().collect() }
    }
    fn run(orders: &Receiver<Option<PathBuf>>, say: &Sender<String>, works: &AtomicBool, volume: f32) {
        let mut deck = Deck::default();
        let mut device: Option<Device> = None;
        let mut used = Instant::now();
        let mut failures = 0;
        loop {
            let order = if device.is_some() { orders.recv_timeout(Duration::from_millis(8)) } else { orders.recv().map_err(|_| RecvTimeoutError::Disconnected) };
            match order {
                Ok(Some(file)) => match std::fs::read(&file).map_err(|e| e.to_string()).and_then(|f| samples(&f)) {
                    Ok(line) => deck.play(line),
                    Err(why) => { let _ = say.send(format!("{}: {why}", file.display())); }
                },
                Ok(None) => deck.stop(),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if deck.busy() {
                used = Instant::now();
                if device.is_none() {
                    match Device::open() {
                        Ok(d) => device = Some(d),
                        Err(code) => { deck = Deck::default(); failures += 1; let _ = say.send(format!("no sound device for his voice (Windows says {code})")); }
                    }
                }
            }
            if let Some(d) = &mut device {
                match d.feed(&mut deck, volume) {
                    Ok(()) => failures = 0,
                    // Headphones pulled out: the next line finds the new device.
                    Err(code) => { (device, deck) = (None, Deck::default()); failures += 1; let _ = say.send(format!("the sound device is gone (Windows says {code})")); }
                }
            }
            if failures >= 3 { works.store(false, Relaxed); return }
            // Not kept open, so that a change of device in Windows counts.
            if used.elapsed().as_secs() > 5 { device = None }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn wav(rate: u32, line: &[i16]) -> Vec<u8> {
        let mut v = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        v.extend(rate.to_le_bytes());
        v.extend((rate * 2).to_le_bytes());
        v.extend([2, 0, 16, 0]);
        // A part nobody asked for, of odd length.
        v.extend(b"LIST\x03\0\0\0abc\0data");
        v.extend((line.len() as u32 * 2).to_le_bytes());
        v.extend(line.iter().flat_map(|s| s.to_le_bytes()));
        v
    }
    #[test]
    fn only_the_right_kind_of_file_is_read() {
        assert_eq!(samples(&wav(48_000, &[1, -2, 300])).unwrap(), [1, -2, 300]);
        assert!(samples(&wav(44_100, &[1])).is_err() && samples(b"RIFF").is_err() && samples(&[]).is_err());
        let whole = wav(48_000, &[7; 50]);
        // Cut short anywhere it is refused or shorter, never a fault.
        for k in 0..whole.len() { assert!(samples(&whole[..k]).is_ok_and(|s| s.len() <= 50) || samples(&whole[..k]).is_err()) }
    }
    #[test]
    fn a_line_that_cuts_in_fades_the_other_out() {
        let mut d = Deck::default();
        let mut out = [0i16; 1000];
        d.fill(&mut out, 1.);
        assert!(!d.busy() && out == [0; 1000]);
        d.play(vec![10_000; 48_000]);
        d.fill(&mut out, 0.5);
        assert!(out.iter().all(|s| *s == 5000));
        d.play(vec![-10_000; 1500]);
        let mut all = vec![];
        for _ in 0..6 { d.fill(&mut out, 0.5); all.extend(out) }
        // No step louder than the change from one to the other's silence, and the new one is said whole.
        assert!(all[..1900].windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] < 10) && all[1919].abs() < 10);
        assert_eq!(all.iter().filter(|s| **s == -5000).count(), 1500);
        assert!(!d.busy() && all[5000] == 0);
        d.play(vec![1000; 48_000]);
        d.stop();
        for _ in 0..3 { d.fill(&mut out, 1.) }
        assert!(!d.busy() && out[999] == 0);
    }
}
