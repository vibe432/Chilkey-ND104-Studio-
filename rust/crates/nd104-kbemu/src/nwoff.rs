//! Where the screen firmware keeps the fields the emulator tests read (offsets in nw_t at 0x801F0000).
//! They move whenever nw_t changes: regenerate with ~/nd104/firmware/nwoff.sh and paste here, or set
//! ND104_NWOFF="name=0x...,name=0x..." to override some for one run.
const DEFAULTS: [(&str, u32); 29] = [("dc_n", 0x6acc), ("dc_len", 0x6ace), ("dc_list", 0x6ad0), ("dc_line", 0x6bd0), ("kl", 0x6734), ("app_cur", 0x2ecc), ("dc_mode", 0x6aac), ("dc_res", 0x6aad), ("dc_at", 0x6aa0), ("dc_fresh", 0x6aae), ("ty_today", 0x6ab8), ("ty_best", 0x6c24), ("pm_phase", 0x67c), ("pm_running", 0x680), ("pm_left", 0x684), ("pm_pick", 0x6a98), ("pm_done", 0x69c), ("sc_app", 0x3838), ("active", 0xc), ("br_ok", 0x6733), ("accent", 0x33b4), ("clk_style", 0x373c), ("clk_layout", 0x373f), ("clk_side", 0x3740), ("clk_os", 0x3741),
    ("ds_row", 0x66a0), ("ds_edit", 0x66a1), ("kb_sleep", 0x6742), ("kb_knob", 0x6744)];

/// Absolute address of a field (0x801F0000 + its offset).
pub fn addr(name: &str) -> u32 {
    let over = std::env::var("ND104_NWOFF").unwrap_or_default();
    let o = over.split(',').filter_map(|kv| kv.split_once('=')).find(|(k, _)| k.trim() == name)
        .and_then(|(_, v)| u32::from_str_radix(v.trim().trim_start_matches("0x"), 16).ok())
        .or_else(|| DEFAULTS.iter().find(|d| d.0 == name).map(|d| d.1))
        .unwrap_or_else(|| panic!("unknown nw_t field {name}"));
    0x801F_0000 + o
}
