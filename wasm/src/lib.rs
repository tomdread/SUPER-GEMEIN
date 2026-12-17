// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 swtdr34mz (SUPER GEMEIN), Tom Dread (WASM bridge)
//
// WebAssembly bridge for SUPER GEMEIN's C DSP engine, matching the AudioWorklet ABI
// used by synths.artomos.org (worklet.js).

mod libc_shim;

#[repr(C)]
struct SgEngine {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn sg_new(sample_rate: f32) -> *mut SgEngine;
    fn sg_free(u: *mut SgEngine);
    fn sg_param(u: *mut SgEngine, p: i32, v: f32);
    fn sg_get(u: *const SgEngine, p: i32) -> f32;
    fn sg_param_max(p: i32) -> f32;
    fn sg_note_on(u: *mut SgEngine, note: i32, vel: f32);
    fn sg_note_off(u: *mut SgEngine, note: i32);
    fn sg_sustain(u: *mut SgEngine, on: i32);
    fn sg_bend(u: *mut SgEngine, v: f32);
    fn sg_modwheel(u: *mut SgEngine, v: f32);
    fn sg_pressure(u: *mut SgEngine, v: f32);
    fn sg_poly_pressure(u: *mut SgEngine, note: i32, v: f32);
    fn sg_brightness(u: *mut SgEngine, v: f32);
    fn sg_expression(u: *mut SgEngine, v: f32);
    fn sg_ribbon(u: *mut SgEngine, touched: i32, pos: f32);
    fn sg_freeze(u: *mut SgEngine, layer: i32, on: i32);
    fn sg_transport(u: *mut SgEngine, bpm: f32, ppq: f64, playing: i32);
    fn sg_all_off(u: *mut SgEngine);
    fn sg_clear_fx(u: *mut SgEngine);
    fn sg_render(u: *mut SgEngine, l: *mut f32, r: *mut f32, n: i32);
    fn sg_seq_play_step(u: *const SgEngine, layer: i32) -> i32;
    fn sg_env(u: *const SgEngine, layer: i32, which: i32) -> f32;
    fn sg_lfo(u: *const SgEngine, layer: i32, which: i32) -> f32;
    fn sg_delay_led(u: *const SgEngine, layer: i32) -> f32;
    fn sg_level(u: *const SgEngine, layer: i32) -> f32;

    fn sgw_nparam() -> i32;
    fn sgw_keymode_idx() -> i32;
    fn sgw_chimera_idx() -> i32;
    fn sgw_tempo_idx() -> i32;
    fn sgw_quality_idx() -> i32;
    fn sgw_volume_idx() -> i32;
    fn sgw_npresets() -> i32;
    fn sgw_preset_name(idx: i32, out: *mut u8, cap: i32) -> i32;
    fn sgw_preset_cat(idx: i32, out: *mut u8, cap: i32) -> i32;
    fn sgw_preset_label(idx: i32, out: *mut u8, cap: i32) -> i32;
    fn sgw_load_preset(u: *mut SgEngine, idx: i32, keep_perf: i32);
    fn sgw_init_layer(u: *mut SgEngine, layer: i32);
    fn sgw_format_param(u: *const SgEngine, p: i32, out: *mut u8, cap: i32) -> i32;
    fn sgw_active_voices(u: *const SgEngine, layer: i32) -> i32;
    fn sgw_tempo_bpm(u: *const SgEngine) -> f32;
}

#[repr(C)]
pub struct GemeinWasm {
    sg: *mut SgEngine,
    sr: f32,
    training: bool,
    pending_announce: bool,
    announce_buf: [u8; 256],
    announce_len: usize,
    shift_last_sample: u64,
    sample_clock: u64,
    preset_idx: u8,
    midi_clock_running: bool,
    midi_clock_ppq: f64,
    midi_clock_bpm: f32,
    midi_clock_last_sample: u64,
    midi_clock_has_last: bool,
}

impl GemeinWasm {
    fn queue_text(&mut self, bytes: &[u8]) {
        let len = bytes.len().min(self.announce_buf.len() - 1);
        self.announce_buf[..len].copy_from_slice(&bytes[..len]);
        self.announce_buf[len] = 0;
        self.announce_len = len;
        self.pending_announce = true;
    }

    fn announce_param(&mut self, p: i32) {
        let mut tmp = [0u8; 256];
        let n = unsafe { sgw_format_param(self.sg, p, tmp.as_mut_ptr(), tmp.len() as i32) };
        if n > 0 {
            self.queue_text(&tmp[..n as usize]);
        }
    }

    fn norm_to_raw(p: i32, norm: f32) -> f32 {
        let hi = unsafe { sg_param_max(p) };
        norm.clamp(0.0, 1.0) * hi
    }

    fn raw_to_norm(p: i32, raw: f32) -> f32 {
        let hi = unsafe { sg_param_max(p) };
        if hi.abs() < 1e-9 {
            0.0
        } else {
            (raw / hi).clamp(0.0, 1.0)
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn gemein_new(sample_rate: f32) -> *mut GemeinWasm {
    let sr = if sample_rate > 1000.0 { sample_rate } else { 44100.0 };
    let sg = unsafe { sg_new(sr) };
    if sg.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        // Start on preset 0 (GEMEIN PAD — signature binaural dual super-saw pad).
        // Use ECO 1x oversampling by default in browser AudioWorklets for rock-solid 20-voice polyphony.
        sgw_load_preset(sg, 0, 0);
        sg_param(sg, sgw_quality_idx(), 0.0);
        sg_param(sg, sgw_tempo_idx(), (124.0 - 30.0) / 270.0);
        sg_param(sg, sgw_volume_idx(), 0.8);
    }
    let state = Box::new(GemeinWasm {
        sg,
        sr,
        training: false,
        pending_announce: false,
        announce_buf: [0u8; 256],
        announce_len: 0,
        shift_last_sample: 0,
        sample_clock: 0,
        preset_idx: 0,
        midi_clock_running: false,
        midi_clock_ppq: 0.0,
        midi_clock_bpm: 124.0,
        midi_clock_last_sample: 0,
        midi_clock_has_last: false,
    });
    Box::into_raw(state)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_free(eng: *mut GemeinWasm) {
    if eng.is_null() {
        return;
    }
    unsafe {
        let state = Box::from_raw(eng);
        sg_free(state.sg);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_param_count(_eng: *const GemeinWasm) -> i32 {
    unsafe { sgw_nparam() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_set_param(eng: *mut GemeinWasm, p: i32, norm: f32, user: i32) {
    if eng.is_null() {
        return;
    }
    let s = unsafe { &mut *eng };
    if s.training && user != 0 {
        s.announce_param(p);
        return;
    }
    let raw = GemeinWasm::norm_to_raw(p, norm);
    unsafe { sg_param(s.sg, p, raw) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_get_param(eng: *const GemeinWasm, p: i32) -> f32 {
    if eng.is_null() {
        return 0.0;
    }
    let s = unsafe { &*eng };
    let raw = unsafe { sg_get(s.sg, p) };
    GemeinWasm::raw_to_norm(p, raw)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_format_param(
    eng: *const GemeinWasm,
    p: i32,
    buf: *mut u8,
    cap: i32,
) -> i32 {
    if eng.is_null() || buf.is_null() || cap <= 0 {
        return 0;
    }
    let s = unsafe { &*eng };
    unsafe { sgw_format_param(s.sg, p, buf, cap) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_touch_param(eng: *mut GemeinWasm, p: i32) {
    if eng.is_null() {
        return;
    }
    let s = unsafe { &mut *eng };
    if s.training {
        s.announce_param(p);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_set_training(eng: *mut GemeinWasm, on: i32) {
    if eng.is_null() {
        return;
    }
    let s = unsafe { &mut *eng };
    s.training = on != 0;
    s.queue_text(if s.training { b"Training Mode on" } else { b"Training Mode off" });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_shift(eng: *mut GemeinWasm, down: i32) {
    if eng.is_null() || down == 0 {
        return;
    }
    let s = unsafe { &mut *eng };
    let window = (s.sr * 0.45) as u64;
    if s.shift_last_sample > 0 && s.sample_clock.saturating_sub(s.shift_last_sample) <= window {
        s.shift_last_sample = 0;
        s.training = !s.training;
        s.queue_text(if s.training { b"Training Mode on" } else { b"Training Mode off" });
    } else {
        s.shift_last_sample = s.sample_clock.max(1);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_sysex(eng: *const GemeinWasm, _a: i32, _b: i32, _c: i32) -> i32 {
    if eng.is_null() {
        return -1;
    }
    let s = unsafe { &*eng };
    if s.pending_announce { 0 } else { -1 }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_announcement(eng: *mut GemeinWasm, buf: *mut u8, cap: i32) -> i32 {
    if eng.is_null() || buf.is_null() || cap <= 0 {
        return 0;
    }
    let s = unsafe { &mut *eng };
    s.pending_announce = false;
    let n = s.announce_len.min((cap - 1) as usize);
    unsafe {
        std::ptr::copy_nonoverlapping(s.announce_buf.as_ptr(), buf, n);
        *buf.add(n) = 0;
    }
    n as i32
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_preset_count(_eng: *const GemeinWasm) -> i32 {
    unsafe { sgw_npresets() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_preset_name(
    _eng: *const GemeinWasm,
    idx: i32,
    buf: *mut u8,
    cap: i32,
) -> i32 {
    unsafe { sgw_preset_name(idx, buf, cap) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_preset_cat(
    _eng: *const GemeinWasm,
    idx: i32,
    buf: *mut u8,
    cap: i32,
) -> i32 {
    unsafe { sgw_preset_cat(idx, buf, cap) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_preset_label(
    _eng: *const GemeinWasm,
    idx: i32,
    buf: *mut u8,
    cap: i32,
) -> i32 {
    unsafe { sgw_preset_label(idx, buf, cap) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_load_preset(eng: *mut GemeinWasm, idx: i32) {
    if eng.is_null() {
        return;
    }
    let s = unsafe { &mut *eng };
    let count = unsafe { sgw_npresets() };
    if idx < 0 || idx >= count {
        return;
    }
    unsafe { sgw_load_preset(s.sg, idx, 1) };
    s.preset_idx = idx as u8;
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_button(eng: *mut GemeinWasm, btn: i32) {
    if eng.is_null() {
        return;
    }
    let s = unsafe { &mut *eng };
    if s.training {
        let msg: &[u8] = match btn {
            0 => b"Init Upper: resets Upper layer controls to Init Patch",
            1 => b"Init Lower: resets Lower layer controls to Init Patch",
            2 => b"Clear FX: flushes delay and reverb tails",
            3 => b"All notes off",
            _ => b"Panel button",
        };
        s.queue_text(msg);
        return;
    }
    unsafe {
        match btn {
            0 => {
                sgw_init_layer(s.sg, 0);
                s.queue_text(b"Upper layer initialized");
            }
            1 => {
                sgw_init_layer(s.sg, 1);
                s.queue_text(b"Lower layer initialized");
            }
            2 => {
                sg_clear_fx(s.sg);
                s.queue_text(b"FX tails cleared");
            }
            3 => sg_all_off(s.sg),
            _ => {}
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_ribbon(eng: *mut GemeinWasm, touched: i32, pos: f32) {
    if eng.is_null() {
        return;
    }
    let s = unsafe { &mut *eng };
    unsafe { sg_ribbon(s.sg, if touched != 0 { 1 } else { 0 }, pos.clamp(0.0, 1.0)) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_bend(eng: *mut GemeinWasm, val: f32) {
    if eng.is_null() {
        return;
    }
    let s = unsafe { &mut *eng };
    unsafe { sg_bend(s.sg, val.clamp(-1.0, 1.0)) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_modwheel(eng: *mut GemeinWasm, val: f32) {
    if eng.is_null() {
        return;
    }
    let s = unsafe { &mut *eng };
    unsafe { sg_modwheel(s.sg, val.clamp(0.0, 1.0)) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_process(
    eng: *mut GemeinWasm,
    out_l: *mut f32,
    out_r: *mut f32,
    frames: i32,
    midi_ptr: *const u8,
    midi_count: i32,
    _midi_out_ptr: *mut u8,
    _midi_out_cap: i32,
) -> i32 {
    if eng.is_null() || out_l.is_null() || out_r.is_null() || frames <= 0 {
        return 0;
    }
    let s = unsafe { &mut *eng };

    if !midi_ptr.is_null() && midi_count > 0 {
        for i in 0..midi_count as usize {
            let base = unsafe { midi_ptr.add(i * 8) };
            let ev_frame = unsafe {
                i32::from_le_bytes([*base, *base.add(1), *base.add(2), *base.add(3)])
            }
            .max(0) as u64;
            let len = unsafe { *base.add(4) };
            if len == 0 {
                continue;
            }
            let b0 = unsafe { *base.add(5) };
            let b1 = unsafe { *base.add(6) };
            let b2 = unsafe { *base.add(7) };
            match b0 {
                0xFA => {
                    s.midi_clock_running = true;
                    s.midi_clock_ppq = 0.0;
                    s.midi_clock_has_last = false;
                }
                0xFC => {
                    s.midi_clock_running = false;
                    s.midi_clock_has_last = false;
                }
                0xF8 => {
                    let at = s.sample_clock + ev_frame;
                    if s.midi_clock_has_last && at > s.midi_clock_last_sample {
                        let dt = (at - s.midi_clock_last_sample) as f32 / s.sr;
                        if dt > 0.001 && dt < 1.0 {
                            let est = 60.0 / (dt * 24.0);
                            if (20.0..=320.0).contains(&est) {
                                s.midi_clock_bpm = s.midi_clock_bpm * 0.8 + est * 0.2;
                            }
                        }
                    }
                    s.midi_clock_last_sample = at;
                    s.midi_clock_has_last = true;
                    if s.midi_clock_running {
                        s.midi_clock_ppq += 1.0 / 24.0;
                    }
                }
                _ => {
                    let status = b0 & 0xF0;
                    unsafe {
                        match status {
                            0x90 => {
                                if b2 > 0 {
                                    sg_note_on(s.sg, b1 as i32, (b2 as f32) / 127.0);
                                } else {
                                    sg_note_off(s.sg, b1 as i32);
                                }
                            }
                            0x80 => sg_note_off(s.sg, b1 as i32),
                            0xA0 => sg_poly_pressure(s.sg, b1 as i32, (b2 as f32) / 127.0),
                            0xD0 => sg_pressure(s.sg, (b1 as f32) / 127.0),
                            0xE0 => {
                                let raw14 = ((b2 as i32) << 7) | (b1 as i32);
                                sg_bend(s.sg, ((raw14 - 8192) as f32) / 8192.0);
                            }
                            0xB0 => match b1 {
                                1 => sg_modwheel(s.sg, (b2 as f32) / 127.0),
                                11 => sg_expression(s.sg, (b2 as f32) / 127.0),
                                64 => sg_sustain(s.sg, if b2 >= 64 { 1 } else { 0 }),
                                69 => sg_freeze(s.sg, -1, if b2 >= 64 { 1 } else { 0 }),
                                74 => sg_brightness(s.sg, (b2 as f32) / 127.0),
                                120 | 123 => sg_all_off(s.sg),
                                _ => {}
                            },
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    unsafe {
        if s.midi_clock_running {
            sg_transport(s.sg, s.midi_clock_bpm, s.midi_clock_ppq, 1);
        } else {
            sg_transport(s.sg, sgw_tempo_bpm(s.sg), 0.0, 0);
        }
        sg_render(s.sg, out_l, out_r, frames);
    }
    s.sample_clock = s.sample_clock.wrapping_add(frames as u64);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gemein_status(eng: *const GemeinWasm, out: *mut u8) {
    if eng.is_null() || out.is_null() {
        return;
    }
    let s = unsafe { &*eng };
    let buf = unsafe { std::slice::from_raw_parts_mut(out, 40) };
    buf.fill(0);
    unsafe {
        buf[0] = sgw_active_voices(s.sg, 0) as u8;
        buf[1] = sgw_active_voices(s.sg, 1) as u8;
        buf[2] = sg_get(s.sg, sgw_keymode_idx()).round() as u8;
        buf[3] = if s.training { 1 } else { 0 };
        buf[4] = if sg_get(s.sg, sgw_chimera_idx()) > 0.5 { 1 } else { 0 };
        buf[5] = s.preset_idx;
        let ps0 = sg_seq_play_step(s.sg, 0);
        let ps1 = sg_seq_play_step(s.sg, 1);
        buf[6] = if ps0 < 0 { 255 } else { ps0 as u8 };
        buf[7] = if ps1 < 0 { 255 } else { ps1 as u8 };
        buf[8..12].copy_from_slice(&sg_level(s.sg, 0).to_le_bytes());
        buf[12..16].copy_from_slice(&sg_level(s.sg, 1).to_le_bytes());
        buf[16..20].copy_from_slice(&sg_env(s.sg, 0, 0).to_le_bytes());
        buf[20..24].copy_from_slice(&sg_env(s.sg, 0, 1).to_le_bytes());
        buf[24..28].copy_from_slice(&sg_lfo(s.sg, 0, 0).to_le_bytes());
        buf[28..32].copy_from_slice(&sg_lfo(s.sg, 0, 1).to_le_bytes());
        buf[32..36].copy_from_slice(&sg_delay_led(s.sg, 0).to_le_bytes());
        buf[36..40].copy_from_slice(&sgw_tempo_bpm(s.sg).to_le_bytes());
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn web_alloc(len: usize) -> *mut u8 {
    let mut buf = vec![0u8; len.max(1)].into_boxed_slice();
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn web_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len.max(1))) });
    }
}
