/* SPDX-License-Identifier: MPL-2.0
 * Copyright (C) 2026 swtdr34mz (SUPER GEMEIN), Tom Dread (WASM bridge)
 * C-side helpers for SUPER GEMEIN WASM exports. */
#include "gemein.h"
#include "presets.h"
#include "curves.h"
#include <math.h>
#include <stdio.h>
#include <string.h>

int sgw_nparam(void) { return SG_NPARAM; }
int sgw_mp_count(void) { return MP_COUNT; }
int sgw_keymode_idx(void) { return P_KEYMODE; }
int sgw_chimera_idx(void) { return P_CHIMERA; }
int sgw_tempo_idx(void) { return P_TEMPO; }
int sgw_quality_idx(void) { return P_QUALITY; }
int sgw_volume_idx(void) { return P_VOLUME; }
int sgw_npresets(void) { return SG_NLEGACY; }

int sgw_preset_name(int idx, char *out, int cap)
{
    if (idx < 0 || idx >= SG_NLEGACY || cap <= 0) return 0;
    int n = snprintf(out, (size_t)cap, "%s", SG_LEGACY[idx].name);
    return n < 0 ? 0 : (n >= cap ? cap - 1 : n);
}

int sgw_preset_cat(int idx, char *out, int cap)
{
    if (idx < 0 || idx >= SG_NLEGACY || cap <= 0) return 0;
    int n = snprintf(out, (size_t)cap, "%s", SG_LEGACY[idx].category);
    return n < 0 ? 0 : (n >= cap ? cap - 1 : n);
}

int sgw_preset_label(int idx, char *out, int cap)
{
    if (idx < 0 || idx >= SG_NLEGACY || cap <= 0) return 0;
    int n = snprintf(out, (size_t)cap, "%s · %s", SG_LEGACY[idx].name, SG_LEGACY[idx].category);
    return n < 0 ? 0 : (n >= cap ? cap - 1 : n);
}

void sgw_load_preset(sg_t *u, int idx, int keep_perf)
{
    if (!u || idx < 0 || idx >= SG_NLEGACY) return;
    float vals[SG_NPARAM];
    sg_legacy_values(idx, vals);
    for (int p = 0; p < SG_NPARAM; p++) {
        if (keep_perf && (p == P_VOLUME || p == P_QUALITY || p == P_TEMPO)) continue;
        sg_param(u, p, vals[p]);
    }
    for (int l = 0; l < 2; l++) {
        sg_seq_t seq;
        sg_legacy_seq(idx, l, &seq);
        sg_seq_set(u, l, &seq);
    }
    sg_clear_fx(u);
}

void sgw_init_layer(sg_t *u, int layer)
{
    if (!u) return;
    int m = layer ? 1 : 0;
    for (int i = 0; i < MP_COUNT; i++) {
        int p = PP(m, i);
        sg_param(u, p, SG_LAYER_PARAMS[i].def);
    }
    sg_seq_clear(u, m);
}

int sgw_format_param(const sg_t *u, int p, char *out, int cap)
{
    if (!u || p < 0 || p >= SG_NPARAM || cap <= 0) return 0;
    const sg_param_t *info = sg_param_info(p);
    if (!info) return 0;
    char val[64];
    sg_value_text(p, sg_get(u, p), val, (int)sizeof(val));
    int n = snprintf(out, (size_t)cap, "%s: %s", info->name, val);
    return n < 0 ? 0 : (n >= cap ? cap - 1 : n);
}

int sgw_active_voices(const sg_t *u, int layer)
{
    if (!u) return 0;
    int notes[24];
    int count = sg_voices(u, layer ? 1 : 0, notes);
    int active = 0;
    for (int i = 0; i < count && i < 24; i++) if (notes[i] >= 0) active++;
    return active;
}

float sgw_tempo_bpm(const sg_t *u)
{
    if (!u) return 120.0f;
    return uc_tempo(sg_get(u, P_TEMPO));
}
