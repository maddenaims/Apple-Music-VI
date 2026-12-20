-- Apple Music VI. Adapted from LimPack v1.1.1. Original renderer handles only screen/glass.
local HOTKEY = "F8"
-- State is read locally by the .asi (Windows media controls, < 1 ms, no
-- network), so polling only while the app is open costs next to nothing.
local POLL_SECONDS = 1.5
local DIR = "apple_phone/"
local LOGO = DIR .. "icon.png"
-- The Apple Music tile is a tile of its own that opens a real phone app page (the stock
-- Weather app's), which the app then covers. The game then knows an app is open:
-- B goes back to the home natively and the home's buttons stay with the app.
-- 0 = the old overlay tile (no native page).
local NATIVE_PAGE_APP = 0x5E18DE2B -- Météo

-- Colours are built once: nothing is allocated per frame.
local ACCENT = { 1, 0.24, 0.39, 1 }
local WHITE = { 1, 1, 1, 1 }
local BLACK = { 0, 0, 0, 1 }
local GREY = { 0.70, 0.70, 0.70, 1 }
local DIM = { 0.33, 0.33, 0.33, 1 }
local BG = { 0.07, 0.07, 0.07, 0.98 }
local CARD = { 0.16, 0.16, 0.16, 1 }
local SEL = { 1, 1, 1, 0.09 }
local LIKED = { 0.29, 0.20, 0.84, 1 }
local TOAST_BG = { 0.20, 0.20, 0.20, 0.97 }
local GLOW = {} -- soft rose wash at the top of the player
for i = 0, 9 do
    GLOW[i + 1] = { 0.75, 0.08, 0.19, 0.30 * (1 - i / 10) }
end
local BUTTON_X = { 0.04, 0.27, 0.5, 0.73, 0.96 } -- player buttons, fraction of the width

-- ---------------------------------------------------------------- state --

local st: any = { logged_in = false, apple = false, playing = false, title = "", artist = "", cover = "",
    progress_ms = 0, duration_ms = 0, shuffle = false, volume = -1, routed = false, radio_mod = true }
local st_at = 0.0 -- clock when st arrived, to move the progress bar between polls
local clock = 0.0
local visible = false
local native_page = false -- shown over a real app page opened from the tile
local screen = "player" -- player | library | tracks | login
local focus = 3 -- player buttons: 1 shuffle, 2 prev, 3 play, 4 next, 5 browse
local toast = ""
local toast_left = 0.0
local poll_left = 0.0
local loading = false

-- search: typed on the keyboard, or with the on-screen keyboard on a gamepad
local SEARCH_ROW = { name = "Search", sub = "Apple Music catalog", search = true }
local KEYS = {
    { "a", "b", "c", "d", "e", "f", "g", "h", "i", "j" },
    { "k", "l", "m", "n", "o", "p", "q", "r", "s", "t" },
    { "u", "v", "w", "x", "y", "z", "0", "1", "2", "3" },
    { "4", "5", "6", "7", "8", "9", "sp", "<-", "OK" }, -- OK is two keys wide
}
local MAX_QUERY = 40
local query = ""
local kx, ky = 1, 1
local results: { any } = {}
local res_sel = 1
local library = {SEARCH_ROW, {name="Library Songs",sub="First 20 songs"}}
local lib_sel = 1
local list_kind = "search"
local function cmd(name: string, extra: { [string]: any }?)
    local p: { [string]: any } = extra or {}
    p.cmd = name
    vise.events.emit("apple:cmd", p)
end

local function say(msg: string)
    toast = msg
    toast_left = 4.0
end

-- ---------------------------------------------------------------- draw helpers --

-- Where the drawing goes: VISE's overlay (the app opened with the hotkey), or `rec`, the list
-- of shapes the .asi turns into the picture on the 3D phone. Only official VISE functions are
-- used in this script; the 3D phone and the keys kept from the game are the .asi's (src/phone).
local rec: { string }? = nil
-- Fonts on the 3D phone: the .asi draws them (Segoe UI) and gives each letter's width, in
-- 1/10000 of the font size. These ids never meet VISE's own.
local PHONE_W, PHONE_H = 512, 1024
local PHONE_FONTS: any = { title = 9001, body = 9002, row = 9003, small = 9004, smallb = 9005 }
local FONT_INFO: { [number]: { size: number, bold: boolean } } = {
    [9001] = { size = 44, bold = true },
    [9002] = { size = 30, bold = false },
    [9003] = { size = 28, bold = true },
    [9004] = { size = 24, bold = false },
    [9005] = { size = 22, bold = true },
}
local letter_widths: { [boolean]: { [number]: number } } = { [true] = {}, [false] = {} }

-- Width of a text. VISE's sandbox has no utf8 library: the letters are decoded by hand.
local function measure(s: string, f: number?): number
    local info = if f ~= nil then FONT_INFO[f] else nil
    if info == nil then
        return (vise.ui.measure_text(s, f))
    end
    local widths = letter_widths[info.bold]
    local sum, i, n = 0, 1, #s
    while i <= n do
        local b = string.byte(s, i)
        local code, len = b, 1
        if b >= 0xF0 then
            code, len = b - 0xF0, 4
        elseif b >= 0xE0 then
            code, len = b - 0xE0, 3
        elseif b >= 0xC0 then
            code, len = b - 0xC0, 2
        end
        for k = 1, len - 1 do
            code = code * 64 + (string.byte(s, i + k) or 0x80) % 64
        end
        sum += widths[code] or 5000
        i += len
    end
    return sum * info.size / 10000
end

local hex_of: { [any]: string } = {} -- the colours are the constant tables above
local function hex4(r: number, g: number, b: number, a: number): string
    return string.format("%02x%02x%02x%02x", math.floor(r * 255 + 0.5), math.floor(g * 255 + 0.5),
        math.floor(b * 255 + 0.5), math.floor(a * 255 + 0.5))
end
local function hex(c: { number }): string
    local h = hex_of[c]
    if h == nil then
        h = hex4(c[1], c[2], c[3], c[4])
        hex_of[c] = h
    end
    return h
end

local function outline(x: number, y: number, w: number, h: number, r: number, g: number, b: number, a: number,
    round: number, thick: number)
    if rec ~= nil then
        table.insert(rec, string.format("o %.1f %.1f %.1f %.1f %s %.1f %.1f", x, y, w, h, hex4(r, g, b, a), round, thick))
    else
        vise.ui.draw_rect_outline(x, y, w, h, r, g, b, a, round, thick)
    end
end

local function image(file: string, x: number, y: number, w: number, h: number, a: number): boolean
    if rec ~= nil then
        table.insert(rec, string.format("i %.1f %.1f %.1f %.1f %.2f %s", x, y, w, h, a, file))
        return true
    end
    return vise.ui.draw_image(file, x, y, w, h, 1, 1, 1, a)
end

-- Fonts for the current phone size, loaded once per size (a missing font file
-- is retried every 2 s, not every frame). nil = the overlay's default font.
local F: any = {}
local fonts_h = -1
local fonts_retry = 0.0
local fit_cache: { [string]: { [number]: string } } = {}
local fit_count = 0

local function fonts_for(H: number)
    if rec ~= nil then
        F = PHONE_FONTS
        fonts_h = -1
        return F
    end
    local ok = F.title ~= nil and F.body ~= nil and F.row ~= nil and F.small ~= nil and F.smallb ~= nil
    if H == fonts_h and (ok or clock < fonts_retry) then
        return F
    end
    local function load(file: string, k: number): number?
        return vise.ui.load_font(DIR .. "fonts/" .. file, math.floor(H * k))
    end
    F = {
        title = load("segoeuib.ttf", 0.043),
        body = load("segoeui.ttf", 0.030),
        row = load("segoeuib.ttf", 0.028),
        small = load("segoeui.ttf", 0.024),
        smallb = load("segoeuib.ttf", 0.022),
    }
    fonts_h = H
    fonts_retry = clock + 2.0
    fit_cache = {} -- text widths change with the fonts
    fit_count = 0
    return F
end

local function rect(x: number, y: number, w: number, h: number, c: { number }, r: number?)
    if rec ~= nil then
        if w > 0 and h > 0 then
            table.insert(rec, string.format("r %.1f %.1f %.1f %.1f %s %.1f", x, y, w, h, hex(c), r or 0))
        end
        return
    end
    vise.ui.draw_rect(x, y, w, h, c[1], c[2], c[3], c[4], r)
end

local function line(x1: number, y1: number, x2: number, y2: number, c: { number }, t: number?)
    if rec ~= nil then
        table.insert(rec, string.format("l %.1f %.1f %.1f %.1f %s %.1f", x1, y1, x2, y2, hex(c), t or 1))
        return
    end
    vise.ui.draw_line(x1, y1, x2, y2, c[1], c[2], c[3], c[4], t)
end

-- align: 0 left, 1 centre, 2 right
local function text(x: number, y: number, s: string, c: { number }, f: number?, align: number?)
    if align == 1 or align == 2 then
        local w = measure(s, f)
        x -= if align == 1 then w / 2 else w
    end
    if rec ~= nil then
        local info = FONT_INFO[f or 9004] or FONT_INFO[9004]
        table.insert(rec, string.format("t %.1f %.1f %d %d %s ", x, y, info.size, if info.bold then 1 else 0, hex(c))
            .. (string.gsub(s, "%c", " ")))
        return
    end
    vise.ui.draw_text(x, y, s, c[1], c[2], c[3], c[4], f)
end

-- Shorten s with "..." until it fits maxw (never splits a UTF-8 character).
-- Measured once per text and width, then cached (no string building per frame).
local function fit(s: any, f: number?, maxw: number): string
    local t = if type(s) == "string" then s else tostring(s or "")
    local k = (f or 0) * 100000 + math.floor(maxw)
    local per = fit_cache[t]
    if per ~= nil and per[k] ~= nil then
        return per[k]
    end
    if per == nil then
        if fit_count > 400 then -- songs come and go: keep the cache small
            fit_cache = {}
            fit_count = 0
        end
        per = {}
        fit_cache[t] = per
        fit_count += 1
    end
    local out = t
    if measure(t, f) > maxw then
        local n = #t
        out = ""
        while n > 1 do
            n -= 1
            while n > 1 and bit32.band(string.byte(t, n + 1) or 0, 0xC0) == 0x80 do
                n -= 1
            end
            local cand = string.sub(t, 1, n) .. "..."
            if measure(cand, f) <= maxw then
                out = cand
                break
            end
        end
    end
    per[k] = out
    return out
end

-- Filled triangle from 1px lines, pointing right (or left).
local function tri(x: number, y: number, w: number, h: number, c: { number }, left: boolean?)
    for i = 0, math.floor(h) do
        local len = w * (1 - math.abs(i - h / 2) / (h / 2))
        if left then
            line(x + w - len, y + i, x + w, y + i, c, 1.5)
        else
            line(x, y + i, x + len, y + i, c, 1.5)
        end
    end
end

local function icon_play(cx: number, cy: number, s: number, c: { number })
    tri(cx - s * 0.32, cy - s / 2, s * 0.85, s, c)
end

local function icon_pause(cx: number, cy: number, s: number, c: { number })
    rect(cx - s * 0.38, cy - s / 2, s * 0.26, s, c, 1)
    rect(cx + s * 0.12, cy - s / 2, s * 0.26, s, c, 1)
end

local function icon_skip(cx: number, cy: number, s: number, c: { number }, back: boolean)
    if back then
        rect(cx - s / 2, cy - s / 2, s * 0.14, s, c, 1)
        tri(cx - s * 0.36, cy - s / 2, s * 0.86, s, c, true)
    else
        tri(cx - s / 2, cy - s / 2, s * 0.86, s, c)
        rect(cx + s * 0.36, cy - s / 2, s * 0.14, s, c, 1)
    end
end

local function icon_shuffle(cx: number, cy: number, s: number, c: { number })
    local h = s * 0.35
    line(cx - s / 2, cy - h, cx + s / 2, cy + h, c, 2)
    line(cx - s / 2, cy + h, cx + s / 2, cy - h, c, 2)
    local ex, a = cx + s / 2, s * 0.22
    line(ex, cy - h, ex - a, cy - h, c, 2)
    line(ex, cy - h, ex, cy - h + a, c, 2)
    line(ex, cy + h, ex - a, cy + h, c, 2)
    line(ex, cy + h, ex, cy + h - a, c, 2)
end


local function icon_library(cx: number, cy: number, s: number, c: { number })
    rect(cx - s / 2, cy - s / 2, s * 0.16, s, c, 1)
    rect(cx - s * 0.16, cy - s / 2, s * 0.16, s, c, 1)
    line(cx + s * 0.12, cy - s / 2 + 1, cx + s / 2, cy + s / 2, c, s * 0.16)
end
local function mmss(ms: number): string
    local sec = math.max(0, math.floor(ms / 1000))
    return string.format("%d:%02d", sec // 60, sec % 60)
end

-- ---------------------------------------------------------------- screens --

local function draw_player(X: number, Y: number, W: number, H: number)
    local pad = W * 0.07
    local f_title, f_body, f_small, f_smallb = F.title, F.body, F.small, F.smallb

    -- soft rose glow at the top, like Apple Music's colour wash
    for i = 1, 10 do
        rect(X, Y + (i - 1) * H * 0.05, W, H * 0.05, GLOW[i])
    end

    -- top bar
    line(X + pad, Y + 16, X + pad + 7, Y + 23, WHITE, 2)
    line(X + pad + 7, Y + 23, X + pad + 14, Y + 16, WHITE, 2)
    text(X + W / 2, Y + 8, "APPLE MUSIC", GREY, f_smallb, 1)
    text(X + W / 2, Y + 8 + H * 0.03, if not st.radio_mod then "Desktop" elseif st.routed then "Now Playing" else "Off Air", WHITE, f_small, 1)

    -- cover
    local cs = math.min(W - 2 * pad, H * 0.50)
    local cx0, cy0 = X + (W - cs) / 2, Y + H * 0.10
    if st.cover == "" or not image(st.cover, cx0, cy0, cs, cs, 1) then
        rect(cx0, cy0, cs, cs, CARD, 6)
        image(LOGO, cx0 + cs * 0.32, cy0 + cs * 0.32, cs * 0.36, cs * 0.36, 0.9)
    end

    -- title, artist
    local tx, tw = X + pad, W - 2 * pad
    local ty = cy0 + cs + H * 0.03
    local title = if not st.apple then "Open Apple Music"
        elseif st.title ~= "" then st.title
        else "Start a song on PC"
    text(tx, ty, fit(title, f_title, tw), WHITE, f_title)
    text(tx, ty + H * 0.052, fit(st.artist, f_body, tw), GREY, f_body)

    -- progress
    local py = ty + H * 0.11
    local pos = st.progress_ms + (if st.playing then (clock - st_at) * 1000 else 0)
    local dur = st.duration_ms
    local frac = if dur > 0 then math.clamp(pos / dur, 0, 1) else 0
    frac = math.floor(frac * tw + 0.5) / tw -- whole pixels: the picture changes about once a second
    rect(tx, py, tw, 4, DIM, 2)
    rect(tx, py, tw * frac, 4, WHITE, 2)
    rect(tx + tw * frac - 6, py - 4, 12, 12, WHITE, 6)
    text(tx, py + 10, mmss(math.min(pos, dur)), GREY, f_small)
    text(tx + tw, py + 10, mmss(dur), GREY, f_small, 2)

    -- controls
    local cy = py + H * 0.105
    local R = W * 0.095
    local s = R * 0.62
    local x1, x2, x3, x4, x5 = tx + tw * BUTTON_X[1], tx + tw * BUTTON_X[2], tx + tw * BUTTON_X[3],
        tx + tw * BUTTON_X[4], tx + tw * BUTTON_X[5]
    icon_shuffle(x1, cy, s * 0.9, if st.shuffle then ACCENT else WHITE)
    if st.shuffle then
        rect(x1 - 2, cy + s * 0.7, 4, 4, ACCENT, 2)
    end
    icon_skip(x2, cy, s, WHITE, true)
    rect(x3 - R, cy - R, 2 * R, 2 * R, WHITE, R)
    if st.playing then
        icon_pause(x3, cy, R * 0.8, BLACK)
    else
        icon_play(x3, cy, R * 0.8, BLACK)
    end
    icon_skip(x4, cy, s, WHITE, false)
    icon_library(x5,cy,s,if focus == 5 then ACCENT else WHITE)
    local fx = tx + tw * BUTTON_X[focus]
    local fr = if focus == 3 then R + 5 else s * 0.95
    outline(fx - fr, cy - fr, 2 * fr, 2 * fr, ACCENT[1], ACCENT[2], ACCENT[3], 1, fr, 2)

    -- where the sound goes
    local by = Y + H - H * 0.055
    if focus == 5 then
        text(X+W/2,by,"Search & Library",ACCENT,f_smallb,1)
    elseif st.routed then
        rect(tx, by + 4, 8, 8, ACCENT, 4)
        text(tx + 14, by, "Playing through game audio", ACCENT, f_small)
    elseif st.radio_mod then
        text(tx, by, fit("Tune radio to Apple Music", f_small, tw), GREY, f_small)
    else
        text(tx, by, fit("Desktop audio", f_small, tw), GREY, f_small)
    end
end
local function draw_list(X: number, Y: number, W: number, H: number, heading: string, items: { any },
    sel: number, kind: string)
    local pad = W * 0.06
    local f_title, f_row, f_sub = F.title, F.row, F.small
    text(X + pad, Y + 14, fit(heading, f_title, W - 2 * pad), WHITE, f_title)

    local rh = H * 0.088
    local top = Y + H * 0.12
    local n = math.max(1, math.floor((H * 0.83) / rh))
    local first = math.clamp(sel - n + 1, 1, math.max(1, #items - n + 1))
    if sel < first then
        first = sel
    end
    for i = first, math.min(#items, first + n - 1) do
        local it = items[i]
        local y = top + (i - first) * rh
        if i == sel then
            rect(X + 6, y, W - 12, rh - 4, SEL, 6)
        end
        local th = rh - 12
        local tx = X + pad + th + 10
        if kind == "library" then
            if it.search then -- magnifier
                rect(X + pad, y + 4, th, th, CARD, 3)
                local r = th * 0.22
                outline(X + pad + th * 0.42 - r, y + 4 + th * 0.42 - r, 2 * r, 2 * r,
                    1, 1, 1, 1, r, 2)
                line(X + pad + th * 0.42 + r * 0.7, y + 4 + th * 0.42 + r * 0.7, X + pad + th * 0.76, y + 4 + th * 0.76, WHITE, 2.5)
            elseif it.uri == "liked" then
                rect(X + pad, y + 4, th, th, LIKED, 3)
                text(X + pad + th / 2, y + 4 + th * 0.22, "<3", WHITE, f_row, 1)
            else
                rect(X + pad, y + 4, th, th, CARD, 3)
                image(LOGO, X + pad + th * 0.25, y + 4 + th * 0.25, th * 0.5, th * 0.5, 0.6)
            end
        elseif it.play_all then
            rect(X + pad, y + 4, th, th, ACCENT, th / 2)
            icon_play(X + pad + th / 2 + 2, y + 4 + th / 2, th * 0.45, BLACK)
        elseif kind == "results" then
            rect(X + pad, y + 4, th, th, CARD, 3)
            image(LOGO, X + pad + th * 0.25, y + 4 + th * 0.25, th * 0.5, th * 0.5, 0.6)
        else
            text(X + pad + th / 2, y + rh * 0.28, tostring(i - 1), GREY, f_sub, 1)
        end
        local playing_now = kind ~= "library" and it.name == st.title and st.title ~= ""
        local name_col = if playing_now or it.play_all then ACCENT else WHITE
        text(tx, y + rh * 0.12, fit(it.name, f_row, X + W - pad - tx), name_col, f_row)
        if it.sub ~= nil and it.sub ~= "" then
            text(tx, y + rh * 0.48, fit(it.sub, f_sub, X + W - pad - tx), GREY, f_sub)
        end
    end
    if #items == 0 then
        text(X + W / 2, top + 20, if loading then "Loading..." else "No songs found", GREY, f_sub, 1)
    end
end

local function draw_search(X: number, Y: number, W: number, H: number)
    local pad = W * 0.06
    text(X + pad, Y + 14, "Search", WHITE, F.title)

    -- the text field
    local fy, fh = Y + H * 0.12, H * 0.075
    rect(X + pad, fy, W - 2 * pad, fh, WHITE, 5)
    local shown = if query == "" then "Song or artist..." else fit(query, F.body, W - 2 * pad - 24)
    text(X + pad + 10, fy + fh * 0.2, shown, if query == "" then GREY else BLACK, F.body)
    if query ~= "" and clock % 1 < 0.5 then -- blinking caret
        local cw = measure(shown, F.body)
        rect(X + pad + 12 + cw, fy + fh * 0.2, 2, fh * 0.6, BLACK)
    end

    -- on-screen keyboard (gamepad); a real keyboard types straight into the field
    local kw = (W - 2 * pad) / 10
    local kh = kw * 1.05
    local top = fy + fh + H * 0.04
    for r = 1, #KEYS do
        local row = KEYS[r]
        for c = 1, #row do
            local k = row[c]
            local x, y = X + pad + (c - 1) * kw, top + (r - 1) * kh
            local w = if k == "OK" then kw * 2 else kw
            local sel = r == ky and c == kx
            rect(x + 2, y + 2, w - 4, kh - 4, if k == "OK" then ACCENT elseif sel then WHITE else CARD, 4)
            local col = if k == "OK" or sel then BLACK else WHITE
            text(x + w / 2, y + kh * 0.22, k, col, F.small, 1)
            if sel and k == "OK" then
                outline(x + 1, y + 1, w - 2, kh - 2, 1, 1, 1, 1, 4, 2)
            end
        end
    end
    local hy = top + #KEYS * kh + 8
    text(X + W / 2, hy, "A Type   X Delete   Y Search   B Back", GREY, F.small, 1)

end
vise.events.on("apple:list",function(p)
    if screen == "results" and list_kind == p.kind then
        results = p.items or {}
        res_sel = 1
        loading = false
    end
end)
vise.events.on("apple:state", function(p: any)
    st = p
    st.title = p.title or ""
    st.artist = p.artist or ""
    st.cover = p.cover or ""
    st.progress_ms = p.progress_ms or 0
    st.duration_ms = p.duration_ms or 0
    st_at = clock
end)
vise.events.on("apple:error", function(p)
    loading = false
    say(p.message or "Control unavailable")
end)
-- ---------------------------------------------------------------- input --

-- VISE's vise-mnk plugin plays the keyboard as a gamepad (X is X, Enter is A...): each key would
-- count twice, and typing an x would erase. While a key is down, and just after, the pad is not
-- listened to. A real gamepad never notices.
local keyboard_at = -1.0
local function watch_keyboard()
    local down = vise.input.is_key_down
    for vk = 0x30, 0x5A do -- digits, letters
        if down(vk) then keyboard_at = clock return end
    end
    for _, vk in ipairs({ 0x08, 0x09, 0x0D, 0x10, 0x11, 0x12, 0x1B, 0x20, 0x25, 0x26, 0x27, 0x28 }) do
        if down(vk) then keyboard_at = clock return end
    end
end
local function pad_pressed(button: string): boolean
    return vise.input.pad_just_pressed(button) and clock - keyboard_at > 0.15
end

local function pressed(key: string, pad: string): boolean
    return vise.input.just_pressed(key) or pad_pressed(pad)
end

-- The 3D phone: the .asi (src/phone) puts our picture on it and keeps keys from the game.
-- We send the shapes when they change, and a sign of life twice a second; it answers `live`
-- (our picture is on the phone) and `back` (the game itself saw a Back since we opened: it
-- left the page we cover).
local live = false
local kept_keys, kept_pads = true, true -- false: this launcher's input cannot be filtered
local phone_open, phone_shut = false, 0.0
local opened_at = 0.0
-- Back from the native page: the game takes a moment to slide it away. Our picture stays on it
-- that long, or the stock page (Météo) shows. Seconds left, 0 = not closing.
local PAGE_SHUT_S = 1.0
local closing = 0.0
local hello_at = 0.0
local fonts_known = false
local on_air = false -- the .asi was told the app is open
local sent, sent_keys = "", -1
local paint_at, keep_at = 0.0, 0.0

local KEY_BACK, KEY_TYPING, KEY_NAV = 1, 2, 4

local function to_phone(p: { [string]: any })
    vise.events.emit("spotify:screen", p)
end

-- Over a page of the phone, or over its home screen.
local function wants_phone(): boolean
    return native_page or phone_open
end

-- VISE's overlay takes over when the phone is closed, or its screen is not found in time.
local function use_overlay(): boolean
    return not wants_phone() or (not live and clock - opened_at > 0.7)
end

local function open_app()
    visible = true
    closing = 0.0
    native_page = false
    screen = "player"
    focus = 3
    opened_at = clock
    poll_left = POLL_SECONDS
    cmd("state")
end

local function close_now()
    visible = false
    native_page = false
    screen = "player"
    closing = 0.0
end

local function close_app()
    if visible and native_page and phone_open then
        if closing <= 0 then
            closing = PAGE_SHUT_S
        end
        return
    end
    close_now()
end

vise.events.on("spotify:glass", function(p: any)
    if type(p) ~= "table" then
        return
    end
    if type(p.fonts) == "table" then
        for name, bold in pairs({ regular = false, bold = true }) do
            for _, part in ipairs(p.fonts[name] or {}) do
                for code, width in string.gmatch(part, "(%d+):(%d+)") do
                    letter_widths[bold][tonumber(code) :: number] = tonumber(width) :: number
                end
            end
        end
        fonts_known = true
        fit_cache = {}
        return
    end
    live = p.live == true
    kept_keys, kept_pads = p.keys ~= false, p.pads ~= false
    if visible and native_page and (p.back or 0) > 0 then
        close_app() -- a press too short for this script, not for the game
    end
end)

-- Keys the game must not see now.
local function keys_to_keep(): number
    if closing > 0 then
        return 0 -- the game's home is coming back: everything is for it
    end
    local k = if screen == "player" then 0 else KEY_BACK
    if screen == "search" then
        k += KEY_TYPING
    end
    if phone_open and not native_page then
        k = KEY_BACK + KEY_NAV + (if k >= KEY_TYPING then KEY_TYPING else 0) -- the home screen is under us
    end
    return k
end

-- From the phone tile: the game has opened a real app page, which we cover.
local function open_from_tile()
    open_app()
    native_page = NATIVE_PAGE_APP ~= 0
end

local function type_char(ch: string)
    if #query < MAX_QUERY then
        query ..= ch
    end
end

local function submit_search()
    local q = string.gsub(query, "^%s+", "")
    if q ~= "" then
        results = {}
        res_sel = 1
        loading = true
        screen = "results"
        list_kind = "search"
        cmd("search", { q = q })
    end
end

-- Search field: a real keyboard types straight in (letters, digits, space),
-- a gamepad uses the on-screen keyboard. Keys are only polled on this screen.
local function handle_search(up: boolean, down: boolean, left: boolean, right: boolean)
    local input = vise.input
    for vk = 0x41, 0x5A do -- A..Z
        if input.just_pressed(vk) then type_char(string.char(vk + 32)) end
    end
    for vk = 0x30, 0x39 do -- 0..9
        if input.just_pressed(vk) then type_char(string.char(vk)) end
    end
    for vk = 0x60, 0x69 do -- numpad 0..9
        if input.just_pressed(vk) then type_char(string.char(vk - 0x30)) end
    end
    if input.just_pressed("SPACE") then type_char(" ") end
    if input.just_pressed("ESCAPE") then -- cancel the search, keep what was typed
        screen = "library"
        return
    end
    if input.just_pressed("BACKSPACE") then
        if query == "" then screen = "library" else query = string.sub(query, 1, -2) end
        return
    end
    if input.just_pressed("ENTER") then
        submit_search()
        return
    end

    if up then ky = math.max(1, ky - 1) end
    if down then ky = math.min(#KEYS, ky + 1) end
    if left then kx = math.max(1, kx - 1) end
    if right then kx = kx + 1 end
    kx = math.min(kx, #KEYS[ky])
    if pad_pressed("A") then
        local k = KEYS[ky][kx]
        if k == "OK" then
            submit_search()
        elseif k == "<-" then
            query = string.sub(query, 1, -2)
        else
            type_char(if k == "sp" then " " else k)
        end
    end
    if pad_pressed("X") then query = string.sub(query, 1, -2) end
    if pad_pressed("Y") then submit_search() end
    if pad_pressed("B") then screen = "library" end
end

local function handle_input()
    local up, down = pressed("UP", "DPAD_UP"), pressed("DOWN", "DPAD_DOWN")
    local left, right = pressed("LEFT", "DPAD_LEFT"), pressed("RIGHT", "DPAD_RIGHT")

    -- Over a native page, on the player the game gets B/Backspace and goes back to
    -- the home: the app closes with it. On our other screens the game does not see
    -- B, Backspace or Escape (keys_to_keep), so they go back inside the app; where they
    -- cannot be kept from the game, it left its page all the same: the app closes too.
    if native_page and ((vise.input.just_pressed("BACKSPACE") and (screen == "player" or not kept_keys))
        or (pad_pressed("B") and (screen == "player" or not kept_pads))) then
        close_app()
        return
    end



    if screen == "search" then handle_search(up,down,left,right) return end
    local ok = pressed("ENTER","A")
    local back = pressed("BACKSPACE","B") or vise.input.just_pressed("ESCAPE")
    if screen == "results" then
        if up then res_sel = math.max(1,res_sel-1) end
        if down then res_sel = math.min(#results,res_sel+1) end
        if back then screen = if list_kind=="search" then "search" else "library"
        elseif ok and results[res_sel] then
            cmd("open",{uri=results[res_sel].uri})
            say("Opening Apple Music link")
        end
        return
    end
    if screen == "library" then
        if up then lib_sel=1 end
        if down then lib_sel=2 end
        if back then screen="player"
        elseif ok and lib_sel==1 then screen="search"
        elseif ok then
            list_kind="library"
            results={}
            loading=true
            screen="results"
            cmd("library")
        end
        return
    end
    if back then close_now() return end
    if left then focus = math.max(1,focus-1) end
    if right then focus = math.min(5,focus+1) end
    if down then cmd("repeat") say("Repeat requested") end
    if ok then
        if focus == 5 then screen="library" lib_sel=1 return end
        local actions = {"shuffle","prev","toggle","next"}
        cmd(actions[focus])
    end
end
-- ---------------------------------------------------------------- loop --

local tile_id: number? = nil
local tile_icon: any = nil
local tile_at = 0.0
local tile_said = ""

-- Our tile on the phone's home: VISE's own phone functions, asked again every 15 s until they
-- are ready. With a stock page's id (4th argument) the game opens that real page under us.
local function add_tile()
    local gameui = vise.gameui
    if tile_id ~= nil or clock < tile_at or type(gameui) ~= "table" or not gameui.available()
        or type(gameui.phone) ~= "table" or type(gameui.phone.app_add) ~= "function" then
        return
    end
    tile_at = clock + 15
    local id: any, why: any = nil, "?"
    if tile_icon == nil then
        local key, err = gameui.picture_load(LOGO, "apple_phone")
        tile_icon = if key == false then nil else key
        why = err
    end
    local page = 0
    if tile_icon ~= nil then
        for _, stock in ipairs({ NATIVE_PAGE_APP }) do
            id, why = gameui.phone.app_add("apple_phone", "Apple Music", tile_icon, stock)
            if type(id) == "number" then
                page = stock
                break
            end
            vise.log(string.format("apple_phone: page native 0x%08X refusée (%s)", stock, tostring(why)))
        end
        if type(id) ~= "number" then -- a plain tile: the app then lies over the home screen
            id, why = gameui.phone.app_add("apple_phone", "Apple Music", tile_icon)
        end
    end
    local said: string
    if type(id) == "number" then
        tile_id = id
        NATIVE_PAGE_APP = page
        said = "ajoutée" .. (if page ~= 0 then string.format(" (page native 0x%08X)", page) else "")
    else
        said = "refusée: " .. tostring(why)
    end
    if said ~= tile_said then
        tile_said = said
        vise.log("apple_phone: tuile téléphone " .. said)
    end
end

-- What is on the phone or on the overlay, at any size.
local function draw_app(X: number, Y: number, W: number, H: number, round: number)
    fonts_for(H)
    rect(X, Y, W, H, BG, round)
    if screen=="search" then draw_search(X,Y,W,H)
    elseif screen=="library" then draw_list(X,Y,W,H,"Browse",library,lib_sel,"library")
    elseif screen=="results" then draw_list(X,Y,W,H,if list_kind=="search" then "Open song" else "Library Songs",results,res_sel,"results")
    else draw_player(X,Y,W,H) end
    if toast_left > 0 then
        local f = F.small
        local th = H * 0.07
        rect(X + 10, Y + H - th - 10, W - 20, th, TOAST_BG, 8)
        text(X + 20, Y + H - th - 10 + th * 0.28, fit(toast, f, W - 40), WHITE, f)
    end
end

-- Sends the app to the 3D phone: the shapes when they changed (looked at 20 times a second), else
-- a sign of life. VISE takes 4 KB a string, 32 KB an event: a screen is 2 to 6 KB.
local function update_phone()
    if not fonts_known and clock >= hello_at then
        hello_at = clock + 2
        to_phone({ hello = true })
    end
    if not visible then
        if on_air then
            on_air, live, sent, sent_keys = false, false, "", -1
            to_phone({ off = true })
        end
        return
    end
    local keys = keys_to_keep()
    if fonts_known and wants_phone() and clock >= paint_at then
        paint_at = clock + 0.05
        local shapes: { string } = {}
        rec = shapes
        draw_app(0, 0, PHONE_W, PHONE_H, 0)
        rec = nil
        local parts, part, size = {}, {}, 0
        for _, s in ipairs(shapes) do
            if size + #s + 1 > 3900 then
                table.insert(parts, table.concat(part, "\n"))
                part, size = {}, 0
            end
            table.insert(part, s)
            size += #s + 1
        end
        table.insert(parts, table.concat(part, "\n"))
        local all = table.concat(parts, "\n")
        if all ~= sent and #all < 28000 then
            sent, sent_keys, on_air = all, keys, true
            keep_at = clock + 0.4
            to_phone({ draw = parts, keys = keys })
            return
        end
    end
    if keys ~= sent_keys or clock >= keep_at then
        sent_keys, on_air = keys, true
        keep_at = clock + 0.4
        if not wants_phone() then
            sent = ""
        end
        to_phone({ keep = true, keys = keys, phone = wants_phone() })
    end
end

vise.on_tick(function(dt: number)
    clock += dt
    rec = nil
    toast_left = math.max(0, toast_left - dt)
    add_tile()

    local gameui = vise.gameui
    local phone = if type(gameui) == "table" and type(gameui.phone) == "table" then gameui.phone else nil
    if tile_id ~= nil and phone ~= nil and phone.app_poll(tile_id) == tile_id then
        open_from_tile()
    end

    if vise.input.just_pressed(HOTKEY) then
        if visible then
            close_now()
        else
            open_app()
        end
    end

    -- Closing the game phone closes the app too. Going from the home to an app page can look
    -- like a closed phone for a few frames: only a quarter of a second counts.
    if phone ~= nil then
        if phone.is_open() == true then
            phone_open, phone_shut = true, 0
        elseif phone_open then
            phone_shut += dt
            if phone_shut > 0.25 then
                phone_open = false
                if visible then
                    close_app()
                end
            end
        end
    end

    if closing > 0 then
        closing -= dt
        if closing <= 0 then
            close_now()
        end
    end
    if visible and closing <= 0 then
        watch_keyboard()
        handle_input()
    end
    update_phone()
    if visible then
        poll_left -= dt
        if poll_left <= 0 then
            poll_left = POLL_SECONDS
            cmd("state")
        end
    end
end)

-- The overlay: the phone's place on a 16:9 screen (measured in game, phone held in hand).
vise.ui.on_hud(function()
    if not visible or not use_overlay() then
        return
    end
    local vw, vh = vise.ui.viewport_size()
    if vw <= 0 or vh <= 0 then
        return
    end
    local X, Y, W, H = vw * 0.381, vh * 0.180, vw * 0.188, vh * 0.632
    vise.ui.push_clip_rect(X, Y, W, H)
    draw_app(X, Y, W, H, 14)
    vise.ui.pop_clip_rect()
end)

vise.on_unload(function()
    if on_air then
        to_phone({ off = true })
    end
    local gameui = vise.gameui
    if tile_id ~= nil and type(gameui) == "table" and type(gameui.phone) == "table" then
        gameui.phone.app_remove(tile_id)
    end
end)

