-- ViceHook edition adapted from LimPack v1.1.1; the screens follow Apple Music on the iPhone.
-- State is read locally by the .asi (Windows media controls, < 1 ms, no
-- network), so polling only while the app is open costs next to nothing.
local POLL_SECONDS = 1.5
local DIR = "spotify_phone/"
local LOGO = DIR .. "icon.png"
-- Colours are built once and filled in by set_theme: dark at night, white by day. Nothing is allocated per frame.
local PINK = { 0.98, 0.24, 0.35, 1 }
local WHITE = { 1, 1, 1, 1 }
local TEXT, SOFT, FAINT, TRACK, FILLED, PRESS = {}, {}, {}, {}, {}, {}
local GREY, BG, CARD, SEL, KEY, TRAY, HAIR, BAR, TOAST_BG, BUBBLE = {}, {}, {}, {}, {}, {}, {}, {}, {}, {}
local GLOW = {}
for i = 1, 16 do GLOW[i] = {} end
local THEMES = { -- night, day
    { TEXT, { 1, 1, 1, 1 }, { 0, 0, 0, 1 } },
    { SOFT, { 1, 1, 1, 0.62 }, { 0, 0, 0, 0.58 } }, -- second line on the player
    { FAINT, { 1, 1, 1, 0.45 }, { 0, 0, 0, 0.45 } },
    { TRACK, { 1, 1, 1, 0.24 }, { 0, 0, 0, 0.16 } },
    { FILLED, { 1, 1, 1, 0.80 }, { 0, 0, 0, 0.62 } },
    { PRESS, { 1, 1, 1, 0.17 }, { 0, 0, 0, 0.10 } },
    { GREY, { 0.60, 0.60, 0.63, 1 }, { 0.49, 0.49, 0.52, 1 } }, -- second line on the lists
    { BG, { 0, 0, 0, 1 }, { 1, 1, 1, 1 } },
    { CARD, { 0.17, 0.17, 0.18, 1 }, { 0.935, 0.935, 0.95, 1 } },
    { SEL, { 0.16, 0.16, 0.17, 1 }, { 0.89, 0.89, 0.91, 1 } },
    { KEY, { 0.30, 0.30, 0.32, 1 }, { 1, 1, 1, 1 } },
    { TRAY, { 0.11, 0.11, 0.12, 1 }, { 0.82, 0.83, 0.86, 1 } }, -- behind the keyboard
    { HAIR, { 1, 1, 1, 0.13 }, { 0, 0, 0, 0.12 } },
    { BAR, { 0.085, 0.085, 0.09, 1 }, { 0.97, 0.97, 0.975, 1 } },
    { TOAST_BG, { 0.23, 0.23, 0.25, 1 }, { 0.86, 0.86, 0.88, 1 } },
    { BUBBLE, { 0.30, 0.30, 0.32, 1 }, { 0.69, 0.70, 0.74, 1 } },
}
local theme_day: boolean? = nil

-- ---------------------------------------------------------------- state --

local st: any = { apple = false, playing = false, title = "", artist = "", cover = "", backdrop = "", thumb = "",
    progress_ms = 0, duration_ms = 0, shuffle = false, repeat_mode = 0, volume = 85, routed = false, radio_mod = true }
local st_at = 0.0 -- clock when st arrived, to move the progress bar between polls
local clock = 0.0
local visible = false
local screen = "player" -- player | library | results | search
local PREV, PLAY, NEXT, SHUFFLE, RADIO, REPEAT, LIST, MORE, VOL, STAR = 1, 2, 3, 4, 5, 6, 7, 8, 9, 10
local focus = PLAY
local sheet: any = nil
local page: any = nil -- what an album's or artist's page says about itself (type, name, sub, more)
local trail: { any } = {} -- the screens that led to it, for back
local from_list = false -- player was opened by playing a song from a list; back returns to it at sel
local toast = ""
local toast_left = 0.0
local poll_left = 0.0
local loading = false
local unit = 1 -- pixels per layout unit (the phone's screen is 512 units wide)

-- the on-screen keyboard, as on the iPhone: { key, left, width } in units
local KEYS: any = {}
for r, row in ipairs({ "1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm" }) do
    local line = {}
    local left = 16 + (480 - 48 * #row) / 2
    for i = 1, #row do line[i] = { string.sub(row, i, i), left + (i - 1) * 48, 48 } end
    KEYS[r] = line
end
table.insert(KEYS[4], { "<-", 424, 72 })
KEYS[5] = { { "space", 16, 336 }, { "search", 352, 144 } }
local MAX_QUERY = 40
local query = ""
local kx, ky = 1, 2
local rows: { any } = {} -- the open list
local sel = 1
local list_kind, list_id, list_name = "library", "", ""
local SORTS = { title = "Title", artist = "Artist", album = "Album", added = "Date Added", order = "Playlist Order" }
local sort_of: { [string]: string } = { library = "title", playlist = "order" }
local function sorted_by(): string return sort_of[list_kind] or "order" end
local list_total, list_done = 0, true
local art: { [string]: string } = {} -- covers by title and second line
local art_at, art_for = 0, ""
local found: { any } = {} -- the search results, and the row with the focus when it is not on the keyboard
local found_sel, in_found = 1, false
local SEARCH_FILTERS = { { "top", "Top" }, { "songs", "Songs" }, { "albums", "Albums" }, { "artists", "Artists" } }
local search_filter = 1
local asked, searching, typed_at = "", false, 0 -- the search they are for, one on its way, the last change of the text
local go_found = false -- Search was pressed: on to the results when they come
local picking = false -- the letters at the right edge have the focus
local letter = 1
local letter_first: { [number]: number } = {}
local LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ#"
local library = {
    { name = "Playlists", icon = "list", kind = "playlists" },
    { name = "Songs", icon = "note", kind = "library" },
    { name = "Sync Library", icon = "sync", kind = "sync" },
    { name = "Open in Apple Music", icon = "window", kind = "current" },
    { name = "Imported", icon = "down", kind = "local" },
    { name = "Search", icon = "search", kind = "search" },
}
local lib_sel = 1
local sync_text = ""
local function cmd(name: string, q: string?, uri: string?) send(name, q or "", uri or "") end
local function say(msg: string)
    toast = msg
    toast_left = 3.5
end

local fit_count,fit_cache=0,{}
local function rgba(r,g,b,a)
    return math.round(r*255)*16777216+math.round(g*255)*65536+math.round(b*255)*256+math.round(a*255)
end
local function color(c) return rgba(c[1],c[2],c[3],c[4]) end
local function line(x,y,u,v,c,t) stroke(x,y,u,v,color(c),t or 1) end
local function rect(x,y,w,h,c,r)
    if w>0 and h>0 then box(x,y,w,h,color(c),r or 0) end
end
local function outline(x,y,w,h,r,g,b,a,radius,t)
    local c=rgba(r,g,b,a)
    if radius and radius>=w/2-1 then
        local u,v=x+w,y+h/2
        for i=1,32 do
            local q=i*math.pi/16
            local nx,ny=x+w*(1+math.cos(q))/2,y+h*(1+math.sin(q))/2
            stroke(u,v,nx,ny,c,t or 2)
            u,v=nx,ny
        end
    else
        box(x,y,w,t,c,0) box(x,y+h-t,w,t,c,0)
        box(x,y,t,h,c,0) box(x+w-t,y,t,h,c,0)
    end
end
local function text(x,y,s,c,f,align) label(x,y,s,color(c),f or 17,align or 0) end

local handlers={}
local function on(name,handler) handlers[name]=handler end
function receive(name,p) if handlers[name] then handlers[name](p) end end
local hudMeasure,hudOutline,hudImage,hudRect,hudLine,hudText=measure,outline,image,rect,line,text
local rec: { string }? = nil
-- Fonts on the 3D phone: the .asi draws them (Segoe UI) and gives each letter's width, in
-- 1/10000 of the font size. These ids never meet VISE's own.
local PHONE_W, PHONE_H = 512, 1024
local LARGE, TITLE, BODY, SMALL, TINY, HUGE = 9001, 9002, 9003, 9004, 9005, 9006
local FONT_INFO: { [number]: { size: number, bold: boolean } } = {
    [LARGE] = { size = 46, bold = true },
    [TITLE] = { size = 32, bold = true },
    [BODY] = { size = 27, bold = false },
    [SMALL] = { size = 21, bold = false },
    [TINY] = { size = 17, bold = true },
    [HUGE] = { size = 72, bold = true },
}
local letter_widths: { [boolean]: { [number]: number } } = { [true] = {}, [false] = {} }

-- Width of a text. VISE's sandbox has no utf8 library: the letters are decoded by hand.
local function measure(s: string, f: number?): number
    local info = FONT_INFO[f or SMALL]
    if rec == nil then
        return (hudMeasure(s, info.size * unit))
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

local hex_of: { [any]: string } = {} -- by colour table; emptied when the theme changes
local function hex4(r: number, g: number, b: number, a: number): string
    return string.format("%02x%02x%02x%02x", math.floor(r * 255 + 0.5), math.floor(g * 255 + 0.5),
        math.floor(b * 255 + 0.5), math.floor(a * 255 + 0.5))
end
local function set_theme(on: boolean)
    theme_day = on
    for _, t in ipairs(THEMES) do
        local from = if on then t[3] else t[2]
        for i = 1, 4 do t[1][i] = from[i] end
    end
    for i = 1, 16 do
        local k = 1 - (i - 1) / 22
        local g = GLOW[i]
        if on then g[1], g[2], g[3] = 1 - 0.04 * k, 1 - 0.16 * k, 1 - 0.13 * k else g[1], g[2], g[3] = 0.30 * k, 0.10 * k, 0.14 * k end
        g[4] = 1
    end
    hex_of = {}
end
-- Pictures with baked-in corners come in two: the day one has the first digit of its name 8 higher.
local day_name: { [string]: string } = {}
local function themed(file: string): string
    if not theme_day or file == "" then return file end
    local d = day_name[file]
    if d == nil then
        local head, digit, rest = string.match(file, "^(.-covers/)(%x)(.*)$")
        d = if head then head .. string.format("%x", tonumber(digit, 16) + 8) .. rest else file
        day_name[file] = d
    end
    return d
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
        hudOutline(x, y, w, h, r, g, b, a, round, thick)
    end
end

local function image(file: string, x: number, y: number, w: number, h: number, a: number): boolean
    if rec ~= nil then
        table.insert(rec, string.format("i %.1f %.1f %.1f %.1f %.2f %s", x, y, w, h, a, file))
        return true
    end
    return hudImage(file,x,y,w,h,a)
end

-- Fonts for the current phone size, loaded once per size (a missing font file

local function rect(x: number, y: number, w: number, h: number, c: { number }, r: number?)
    if rec ~= nil then
        if w > 0 and h > 0 then
            table.insert(rec, string.format("r %.1f %.1f %.1f %.1f %s %.1f", x, y, w, h, hex(c), r or 0))
        end
        return
    end
    hudRect(x,y,w,h,c,r)
end

local function line(x1: number, y1: number, x2: number, y2: number, c: { number }, t: number?)
    if rec ~= nil then
        table.insert(rec, string.format("l %.1f %.1f %.1f %.1f %s %.1f", x1, y1, x2, y2, hex(c), t or 1))
        return
    end
    hudLine(x1,y1,x2,y2,c,t)
end

-- align: 0 left, 1 centre, 2 right
local function text(x: number, y: number, s: string, c: { number }, f: number?, align: number?)
    if align == 1 or align == 2 then
        local w = measure(s, f)
        x -= if align == 1 then w / 2 else w
    end
    if rec ~= nil then
        local info = FONT_INFO[f or SMALL]
        table.insert(rec, string.format("t %.1f %.1f %d %d %s ", x, y, info.size, if info.bold then 1 else 0, hex(c))
            .. (string.gsub(s, "%c", " ")))
        return
    end
    hudText(x,y,s,c,FONT_INFO[f or SMALL].size*unit,0)
end

local function fit(s: any, f: number?, maxw: number): string
    local t = if type(s) == "string" then s else tostring(s or "")
    local k = (f or 0) * 100000 + math.floor(maxw) + (if rec then 0 else 50000)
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

-- ---------------------------------------------------------------- icons --

-- Filled triangle from lines, pointing right (or left).
local function tri(x: number, y: number, w: number, h: number, c: { number }, left: boolean?)
    local n = math.max(2, math.floor(h / unit / 1.2))
    for i = 0, n do
        local len = w * (1 - math.abs(i - n / 2) / (n / 2))
        local at = y + h * i / n
        if left then line(x + w - len, at, x + w, at, c, 1.7 * unit) else line(x, at, x + len, at, c, 1.7 * unit) end
    end
end
local function icon_play(cx, cy, s, c) tri(cx - s * 0.34, cy - s / 2, s * 0.88, s, c) end
local function icon_pause(cx, cy, s, c)
    rect(cx - s * 0.40, cy - s / 2, s * 0.28, s, c, s * 0.07)
    rect(cx + s * 0.12, cy - s / 2, s * 0.28, s, c, s * 0.07)
end
local function icon_skip(cx, cy, s, c, back)
    local w = s * 0.62
    tri(cx - w, cy - s * 0.36, w, s * 0.72, c, back)
    tri(cx, cy - s * 0.36, w, s * 0.72, c, back)
end
local function icon_shuffle(cx, cy, s, c)
    local h, t = s * 0.28, 2.6 * unit
    for _, d in { -1, 1 } do
        line(cx - s / 2, cy + d * h, cx - s * 0.18, cy + d * h, c, t)
        line(cx - s * 0.18, cy + d * h, cx + s * 0.16, cy - d * h, c, t)
        line(cx + s * 0.16, cy - d * h, cx + s / 2, cy - d * h, c, t)
        local y = cy + d * h
        line(cx + s / 2, y, cx + s * 0.34, y - s * 0.15, c, t)
        line(cx + s / 2, y, cx + s * 0.34, y + s * 0.15, c, t)
    end
end
local function icon_repeat(cx, cy, s, c, one)
    local w, h, a, t = s * 0.48, s * 0.28, s * 0.14, 2.6 * unit
    for _, d in { -1, 1 } do -- the upper half points right, the lower one left
        line(cx + d * w, cy - d * h * 0.2, cx + d * w, cy + d * h, c, t)
        line(cx + d * w, cy + d * h, cx - d * w * 0.75, cy + d * h, c, t)
        line(cx - d * w * 0.75, cy + d * h, cx - d * w * 0.4, cy + d * h - a, c, t)
        line(cx - d * w * 0.75, cy + d * h, cx - d * w * 0.4, cy + d * h + a, c, t)
    end
    if one then text(cx + w + 8 * unit, cy - s * 0.62, "1", c, TINY) end
end
local function icon_list(cx, cy, s, c)
    for i = -1, 1 do
        rect(cx - s / 2, cy + i * s * 0.32 - 2 * unit, 4 * unit, 4 * unit, c, 2 * unit)
        rect(cx - s * 0.30, cy + i * s * 0.32 - 1.5 * unit, s * 0.80, 3 * unit, c, 1.5 * unit)
    end
end
local function icon_more(cx, cy, s, c)
    local r = math.max(2, s * 0.11)
    for i = -1, 1 do
        rect(cx + i * s * 0.34 - r, cy - r, 2 * r, 2 * r, c, r)
    end
end
local function icon_note(cx, cy, s, c)
    local t = math.max(2, s * 0.09)
    line(cx - s * 0.17, cy + s * 0.32, cx - s * 0.17, cy - s * 0.32, c, t)
    line(cx + s * 0.37, cy + s * 0.20, cx + s * 0.37, cy - s * 0.44, c, t)
    line(cx - s * 0.20, cy - s * 0.30, cx + s * 0.40, cy - s * 0.42, c, t * 1.9)
    rect(cx - s * 0.43, cy + s * 0.20, s * 0.30, s * 0.23, c, s * 0.11)
    rect(cx + s * 0.11, cy + s * 0.08, s * 0.30, s * 0.23, c, s * 0.11)
end
local function icon_person(cx, cy, s, c)
    rect(cx - s * 0.20, cy - s * 0.46, s * 0.40, s * 0.40, c, s * 0.20)
    rect(cx - s * 0.40, cy + s * 0.04, s * 0.80, s * 0.42, c, s * 0.20)
end
local function icon_search(cx, cy, s, c)
    local r = s * 0.34
    outline(cx - s * 0.46, cy - s * 0.46, 2 * r, 2 * r, c[1], c[2], c[3], c[4], r, 3 * unit)
    line(cx + s * 0.14, cy + s * 0.14, cx + s * 0.46, cy + s * 0.46, c, 3.4 * unit)
end
local function icon_radio(cx, cy, s, c) -- a dot and its waves
    rect(cx - s * 0.07, cy - s * 0.07, s * 0.14, s * 0.14, c, s * 0.07)
    for _, side in { -1, 1 } do
        for k = 1, 2 do
            local r = s * (0.08 + 0.19 * k)
            for i = -3, 2 do
                local p, q = i * 0.28, (i + 1) * 0.28
                line(cx + side * r * math.cos(p), cy + r * math.sin(p), cx + side * r * math.cos(q), cy + r * math.sin(q), c, 2.6 * unit)
            end
        end
    end
end
local function icon_window(cx, cy, s, c)
    outline(cx - s * 0.46, cy - s * 0.36, s * 0.92, s * 0.72, c[1], c[2], c[3], c[4], 4 * unit, 2.6 * unit)
    rect(cx - s * 0.46, cy - s * 0.36, s * 0.92, s * 0.18, c, 3 * unit)
end
local function icon_down(cx, cy, s, c)
    local t = 3 * unit
    line(cx, cy - s * 0.4, cx, cy + s * 0.2, c, t)
    line(cx, cy + s * 0.2, cx - s * 0.22, cy, c, t)
    line(cx, cy + s * 0.2, cx + s * 0.22, cy, c, t)
    line(cx - s * 0.4, cy + s * 0.42, cx + s * 0.4, cy + s * 0.42, c, t)
end
-- Five points; filled by smaller and smaller ones inside.
local function icon_star(cx, cy, s, c, filled)
    for k = if filled then 6 else 1, 1, -1 do
        local r = s * 0.5 * (if filled then k / 6 else 1)
        local px, py
        for i = 0, 10 do
            local q = -math.pi / 2 + i * math.pi / 5
            local d = if i % 2 == 0 then r else r * 0.42
            local x, y = cx + d * math.cos(q), cy + d * math.sin(q)
            if px then line(px, py, x, y, c, if filled then s * 0.13 else 2.4 * unit) end
            px, py = x, y
        end
    end
end
local function chevron(x, y, s, c, left)
    local d = if left then -s * 0.6 else s * 0.6
    line(x - d, y - s, x, y, c, 3 * unit)
    line(x, y, x - d, y + s, c, 3 * unit)
end
local function icon_sync(cx, cy, s, c) -- two arrows in a circle
    local t, rr = 3 * unit, s * 0.40
    for _, d in { 0, math.pi } do
        for i = 0, 7 do
            local p, q = d + 0.35 + i * 0.30, d + 0.35 + (i + 1) * 0.30
            line(cx + rr * math.cos(p), cy + rr * math.sin(p), cx + rr * math.cos(q), cy + rr * math.sin(q), c, t)
        end
        local e = d + 2.75
        local ex, ey = cx + rr * math.cos(e), cy + rr * math.sin(e)
        line(ex, ey, ex + s * 0.20 * math.cos(e - 0.75), ey + s * 0.20 * math.sin(e - 0.75), c, t)
        line(ex, ey, ex + s * 0.20 * math.cos(e - 2.35), ey + s * 0.20 * math.sin(e - 2.35), c, t)
    end
end
local ICON = { search = icon_search, sync = icon_sync, list = icon_list, note = icon_note, window = icon_window, down = icon_down }
local function mmss(ms: number): string
    local sec = math.max(0, math.floor(ms / 1000))
    if sec >= 3600 then return string.format("%d:%02d:%02d", sec // 3600, sec // 60 % 60, sec % 60) end
    return string.format("%d:%02d", sec // 60, sec % 60)
end

-- ---------------------------------------------------------------- screens --
-- X, Y: the screen's corner in pixels; the rest in units of 1/512 of its width. H: its height in units.

local function song_at(): (number, number)
    local pos = st.progress_ms + (if st.playing then (clock - st_at) * 1000 else 0)
    return math.clamp(pos, 0, math.max(0, st.duration_ms)), st.duration_ms
end
-- The cover is at 40, 96 and 432 wide: picture.rs bakes it there into the phone's background.
local function draw_player(X: number, Y: number, H: number)
    local u = unit
    if rec ~= nil and st.backdrop ~= "" then
        image(themed(st.backdrop), X, Y, 512 * u, 1024 * u, 1)
    else
        for i = 1, 16 do rect(X, Y + (i - 1) * H / 16 * u, 512 * u, H / 16 * u + 1, GLOW[i]) end
        if st.cover == "" or not image(st.cover, X + 40 * u, Y + 96 * u, 432 * u, 432 * u, 1) then
            rect(X + 40 * u, Y + 96 * u, 432 * u, 432 * u, CARD, 18 * u)
            icon_note(X + 256 * u, Y + 312 * u, 150 * u, GREY)
        end
    end
    rect(X + 226 * u, Y + 30 * u, 60 * u, 6 * u, TRACK, 3 * u)

    local title = if st.apple and st.title ~= "" then st.title else "Not Playing"
    local artist = if not st.apple then "Open Apple Music on your PC" else st.artist
    text(X + 40 * u, Y + 556 * u, fit(title, TITLE, 322 * u), TEXT, TITLE)
    text(X + 40 * u, Y + 598 * u, fit(artist, BODY, 322 * u), SOFT, BODY)

    local pos, dur = song_at()
    local frac = if dur > 0 then pos / dur else 0
    frac = math.floor(frac * 432 + 0.5) / 432 -- whole units: the picture changes about once a second
    rect(X + 40 * u, Y + 664 * u, 432 * u, 8 * u, TRACK, 4 * u)
    if frac > 0.01 then rect(X + 40 * u, Y + 664 * u, 432 * frac * u, 8 * u, FILLED, 4 * u) end
    text(X + 40 * u, Y + 680 * u, mmss(pos), FAINT, SMALL)
    text(X + 472 * u, Y + 680 * u, "-" .. mmss(dur - pos), FAINT, SMALL, 2)

    local low = math.min(H - 86, 926)
    local vol_y = 846
    local at = { [PREV] = { 112, 768, 50 }, [PLAY] = { 256, 768, 56 }, [NEXT] = { 400, 768, 50 }, [SHUFFLE] = { 76, low, 36 },
        [RADIO] = { 196, low, 36 }, [REPEAT] = { 316, low, 36 }, [LIST] = { 436, low, 36 }, [MORE] = { 452, 590, 26 }, [STAR] = { 396, 590, 26 } }
    rect(X + 374 * u, Y + 568 * u, 44 * u, 44 * u, TRACK, 22 * u)
    rect(X + 430 * u, Y + 568 * u, 44 * u, 44 * u, TRACK, 22 * u)
    if focus == VOL then
        rect(X + 32 * u, Y + (vol_y - 22) * u, 448 * u, 44 * u, PRESS, 22 * u)
    else
        local f = at[focus]
        rect(X + (f[1] - f[3]) * u, Y + (f[2] - f[3]) * u, 2 * f[3] * u, 2 * f[3] * u, PRESS, f[3] * u)
    end
    local vol = math.clamp(st.volume or 85, 0, 100)
    local vc = if focus == VOL then PINK else FILLED
    -- minus icon on left, plus icon on right, slider in the middle
    rect(X + 46 * u, Y + (vol_y - 1.5) * u, 16 * u, 3 * u, if focus == VOL then TEXT else FAINT, 1.5 * u)
    rect(X + 450 * u, Y + (vol_y - 1.5) * u, 16 * u, 3 * u, if focus == VOL then TEXT else FAINT, 1.5 * u)
    rect(X + 456.5 * u, Y + (vol_y - 8) * u, 3 * u, 16 * u, if focus == VOL then TEXT else FAINT, 1.5 * u)
    local bar_h = if focus == VOL then 12 else 8
    rect(X + 78 * u, Y + (vol_y - bar_h / 2) * u, 356 * u, bar_h * u, TRACK, (bar_h / 2) * u)
    if vol > 0 then rect(X + 78 * u, Y + (vol_y - bar_h / 2) * u, 356 * (vol / 100) * u, bar_h * u, vc, (bar_h / 2) * u) end
    local function put(i, icon, size, c, extra) icon(X + at[i][1] * u, Y + at[i][2] * u, size * u, c, extra) end
    put(MORE, icon_more, 26, TEXT)
    put(STAR, icon_star, 26, if st.favorite then PINK else TEXT, st.favorite == true)
    put(PREV, icon_skip, 48, TEXT, true)
    put(PLAY, if st.playing then icon_pause else icon_play, 58, TEXT)
    put(NEXT, icon_skip, 48, TEXT, false)
    put(SHUFFLE, icon_shuffle, 34, if st.shuffle then PINK else SOFT)
    put(RADIO, icon_radio, 46, if st.routed then PINK else SOFT)
    put(REPEAT, icon_repeat, 36, if st.repeat_mode ~= 0 then PINK else SOFT, st.repeat_mode == 1)
    put(LIST, icon_list, 36, SOFT)
    local under = if focus == VOL then (if vol == 0 then "Volume Muted  (< / >)" else "Volume " .. math.floor(vol + 0.5) .. "%  (< / >)")
        elseif focus == SHUFFLE then (if st.shuffle then "Shuffle On" else "Shuffle Off")
        elseif focus == REPEAT then (if st.repeat_mode == 1 then "Repeat Song" elseif st.repeat_mode == 2 then "Repeat All" else "Repeat Off")
        elseif focus == LIST then "Library"
        elseif focus == MORE then "More Options"
        elseif focus == STAR then (if st.favorite then "Favorited" else "Favorite")
        elseif focus == RADIO then (if st.routed then "Turn Radio Off" else "Turn Radio On")
        elseif st.routed then "Apple Music Radio" else "Radio Off"
    text(X + 256 * u, Y + (low + 42) * u, under, if focus == VOL or (st.routed and focus <= NEXT) then PINK else SOFT, SMALL, 1)
end

local TABS = { { "player", "Now Playing" }, { "library", "Library" }, { "search", "Search" } }
-- The song at the bottom and the tabs under it. Returns where the lists end.
local function draw_bottom(X: number, Y: number, H: number): number
    local u = unit
    local top = H - 84
    rect(X, Y + top * u, 512 * u, 84 * u, BAR)
    rect(X, Y + top * u, 512 * u, 1 * u, HAIR)
    local active = if screen == "search" then "search" else "library"
    for i, t in ipairs(TABS) do
        local cx = X + (85 + (i - 1) * 171) * u
        local c = if t[1] == active then PINK else GREY
        local icon: any = if i == 1 then icon_play elseif i == 2 then icon_note else icon_search
        icon(cx, Y + (top + 28) * u, 28 * u, c)
        text(cx, Y + (top + 50) * u, t[2], c, TINY, 1)
    end
    if not st.apple or st.title == "" then return top - 4 end
    top -= 76
    rect(X + 12 * u, Y + top * u, 488 * u, 68 * u, CARD, 16 * u)
    if st.thumb == "" or not image(themed(st.thumb), X + 22 * u, Y + (top + 10) * u, 48 * u, 48 * u, 1) then
        rect(X + 22 * u, Y + (top + 10) * u, 48 * u, 48 * u, SEL, 8 * u)
        icon_note(X + 46 * u, Y + (top + 34) * u, 26 * u, GREY)
    end
    text(X + 84 * u, Y + (top + 15) * u, fit(st.title, BODY, 340 * u), TEXT, BODY)
    local icon = if st.playing then icon_pause else icon_play
    icon(X + 462 * u, Y + (top + 34) * u, 26 * u, TEXT)
    return top - 4
end

local function draw_library(X: number, Y: number, H: number)
    local u = unit
    draw_bottom(X, Y, H)
    text(X + 24 * u, Y + 48 * u, "Library", TEXT, LARGE)
    for i, it in ipairs(library) do
        local y = Y + (130 + (i - 1) * 76) * u
        if i == lib_sel then rect(X + 12 * u, y, 488 * u, 74 * u, SEL, 14 * u) end
        ICON[it.icon](X + 50 * u, y + 37 * u, 32 * u, PINK)
        local more = it.kind == "sync" and sync_text ~= ""
        text(X + 88 * u, y + (if more then 6 else 18) * u, it.name, TEXT, BODY)
        if more then text(X + 88 * u, y + 40 * u, sync_text, GREY, SMALL) end
        if it.kind ~= "sync" then chevron(X + 478 * u, y + 37 * u, 9 * u, GREY) end
        if i ~= lib_sel and i + 1 ~= lib_sel and i < #library then rect(X + 88 * u, y + 75 * u, 400 * u, 1 * u, HAIR) end
    end
end

local function has_letters(): boolean return #rows > 30 and list_kind ~= "playlists" and list_kind ~= "catalog" and sorted_by() ~= "added" end
local function art_key(it: any): string return it.name .. "\31" .. (it.sub or "") end
local ROW = 70
local shown_first, shown_last = 1, 0
local MONTHS = { "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec" }
local function short_date(s: string): string
    local y, m, d = string.match(s, "^(%d+)-(%d+)-(%d+)")
    if y == "9999" then return "Just now" end
    return if y then MONTHS[tonumber(m)] .. " " .. tonumber(d) .. ", " .. y else ""
end
local function draw_row(X: number, y: number, it: any, right: number, on: boolean, hair: boolean)
    local u = unit
    if on then rect(X + 10 * u, y, (right - 4) * u, (ROW - 2) * u, SEL, 12 * u) end
    local file = it.art or art[art_key(it)]
    if file == nil or not image(themed(file), X + 20 * u, y + 7 * u, 54 * u, 54 * u, 1) then
        rect(X + 20 * u, y + 7 * u, 54 * u, 54 * u, CARD, 8 * u)
        local icon: any = if screen == "results" and list_kind == "playlists" then icon_list else icon_note
        icon(X + 47 * u, y + 34 * u, 26 * u, GREY)
    end
    local now = it.name == st.title and st.title ~= ""
    local time = it.time or ""
    if screen == "results" and sorted_by() == "added" and (it.added or "") ~= "" then time = short_date(it.added) end
    local tw = if time ~= "" then measure(time, SMALL) + 14 * u else 0
    local room = (right - 94) * u - tw - (if it.fav then 22 * u else 0)
    local one = it.sub == nil or it.sub == ""
    text(X + 88 * u, y + (if one then 16 else 3) * u, fit(it.name, BODY, room), if now then PINK else TEXT, BODY)
    if not one then text(X + 88 * u, y + 36 * u, fit(it.sub, SMALL, room), GREY, SMALL) end
    if time ~= "" then text(X + right * u, y + 20 * u, time, GREY, SMALL, 2) end
    if it.fav then icon_star(X + right * u - tw - 8 * u, y + 34 * u, 15 * u, PINK, true) end
    if hair then rect(X + 88 * u, y + (ROW - 1) * u, (right - 88) * u, 1 * u, HAIR) end
end
local function draw_results(X: number, Y: number, H: number)
    local u = unit
    local bottom = draw_bottom(X, Y, H)
    chevron(X + 22 * u, Y + 38 * u, 10 * u, PINK, true)
    text(X + 40 * u, Y + 19 * u, if list_kind == "playlist" then "Playlists" elseif list_kind == "catalog" and #trail > 0 then fit(trail[#trail].from, BODY, 300 * u) else "Library", PINK, BODY)
    if not list_done and #rows > 0 and list_total > 0 then
        text(X + 488 * u, Y + 24 * u, "Loading " .. #rows .. " of " .. list_total, GREY, SMALL, 2)
    elseif #rows > 0 then
        text(X + 488 * u, Y + 24 * u, sel .. " of " .. #rows, GREY, SMALL, 2)
    end
    local top = 128
    if list_kind == "catalog" and page and page.type == "album" then
        top = 188
        local one = rows[1]
        local file = if one then one.art or art[art_key(one)] else nil
        if file == nil or not image(themed(file), X + 24 * u, Y + 66 * u, 108 * u, 108 * u, 1) then
            rect(X + 24 * u, Y + 66 * u, 108 * u, 108 * u, CARD, 12 * u)
            icon_note(X + 78 * u, Y + 120 * u, 48 * u, GREY)
        end
        text(X + 148 * u, Y + 66 * u, fit(list_name, TITLE, 340 * u), TEXT, TITLE)
        text(X + 148 * u, Y + 106 * u, fit(page.sub or "", BODY, 340 * u), PINK, BODY)
        text(X + 148 * u, Y + 144 * u, fit(page.more or "", SMALL, 340 * u), GREY, SMALL)
    elseif list_kind == "catalog" and page then
        top = 152
        text(X + 24 * u, Y + 56 * u, fit(list_name, LARGE, 464 * u), TEXT, LARGE)
        text(X + 26 * u, Y + 114 * u, fit(page.sub or "", SMALL, 464 * u), GREY, SMALL)
    elseif sort_of[list_kind] then
        local by = "Sort: " .. SORTS[sorted_by()]
        text(X + 488 * u, Y + 66 * u, by, PINK, SMALL, 2)
        text(X + 488 * u, Y + 94 * u, if pad_held then "SQUARE" else "TAB", GREY, TINY, 2)
        text(X + 24 * u, Y + 56 * u, fit(list_name, LARGE, 452 * u - measure(by, SMALL)), TEXT, LARGE)
    else
        text(X + 24 * u, Y + 56 * u, fit(list_name, LARGE, 464 * u), TEXT, LARGE)
    end
    local n = math.max(1, math.floor((bottom - top) / ROW))
    local strip = has_letters()
    local right = if strip then 468 else 490
    local first = math.clamp(sel - math.floor(n / 2), 1, math.max(1, #rows - n + 1))
    shown_first, shown_last = first, math.min(#rows, first + n - 1)
    for i = first, shown_last do
        draw_row(X, Y + (top + (i - first) * ROW) * u, rows[i], right, i == sel and not picking, i < shown_last and i ~= sel and i + 1 ~= sel)
    end
    if #rows == 0 then
        text(X + 256 * u, Y + 320 * u, if loading then "Loading..." else "No Songs", GREY, BODY, 1)
    end
    if strip then
        local gap = (bottom - top) / #LETTERS
        for i = 1, #LETTERS do
            local y = Y + (top + (i - 1) * gap) * u
            local on = picking and i == letter
            if on then rect(X + 480 * u, y, 24 * u, 24 * u, PINK, 12 * u) end
            text(X + 492 * u, y, string.sub(LETTERS, i, i), if on then WHITE else PINK, TINY, 1)
        end
        if picking then
            local y = math.clamp(top + (letter - 1) * gap - 48, top, bottom - 110)
            rect(X + 356 * u, Y + y * u, 108 * u, 108 * u, BUBBLE, 24 * u)
            text(X + 410 * u, Y + (y + 3) * u, string.sub(LETTERS, letter, letter), TEXT, HUGE, 1)
        end
    end
end

local KEY_STEP, KEY_HIGH = 60, 52
local function draw_search(X: number, Y: number, H: number)
    local u = unit
    text(X + 24 * u, Y + 22 * u, "Search", TEXT, LARGE)
    rect(X + 20 * u, Y + 92 * u, 472 * u, 54 * u, CARD, 14 * u)
    icon_search(X + 50 * u, Y + 119 * u, 24 * u, GREY)
    local shown = if query == "" then "Artists, Songs" else fit(query, BODY, 380 * u)
    text(X + 78 * u, Y + 99 * u, shown, if query == "" then GREY else TEXT, BODY)
    if query ~= "" and not in_found and clock % 1 < 0.5 then rect(X + 80 * u + measure(shown, BODY), Y + 103 * u, 3 * u, 32 * u, PINK) end

    local pill_w = 112
    for i, f in ipairs(SEARCH_FILTERS) do
        local px = X + (20 + (i - 1) * 120) * u
        local on = i == search_filter
        rect(px, Y + 154 * u, pill_w * u, 38 * u, if on then PINK else CARD, 19 * u)
        text(px + (pill_w / 2) * u, Y + 160 * u, f[2], if on then WHITE elseif in_found then TEXT else GREY, SMALL, 1)
    end
    local tray = H - #KEYS * KEY_STEP - 20
    local top = 200
    local n = math.max(1, math.floor((tray - top) / ROW))
    local first = math.clamp(found_sel - math.floor(n / 2), 1, math.max(1, #found - n + 1))
    if not in_found then first = 1 end
    shown_first, shown_last = first, math.min(#found, first + n - 1)
    for i = first, shown_last do
        local on = in_found and i == found_sel
        draw_row(X, Y + (top + (i - first) * ROW) * u, found[i], 490, on,
            i < shown_last and not (in_found and (i == found_sel or i + 1 == found_sel)))
    end
    if #found == 0 then
        text(X + 256 * u, Y + (top + (tray - top) / 2 - 24) * u, if searching then "Searching..." elseif asked ~= "" and asked == query then "No Results"
            else "Find any song in Apple Music", GREY, BODY, 1)
    end

    rect(X, Y + tray * u, 512 * u, (H - tray) * u, TRAY)
    for r, row in ipairs(KEYS) do
        for c, k in ipairs(row) do
            local x, y = X + (k[2] + 3) * u, Y + (tray + 10 + (r - 1) * KEY_STEP) * u
            local w = (k[3] - 6) * u
            local on = r == ky and c == kx and not in_found
            local go = k[1] == "search"
            rect(x, y, w, KEY_HIGH * u, if go then PINK elseif k[1] == "<-" then BUBBLE else KEY, 9 * u)
            if on then rect(x, y, w, KEY_HIGH * u, TEXT, 9 * u) end
            text(x + w / 2, y + (if #k[1] > 2 then 11 else 6) * u, k[1], if on then BG elseif go then WHITE else TEXT, if #k[1] > 2 then SMALL else BODY, 1)
        end
    end
end

-- ---------------------------------------------------------------- events --

local function letter_of(name: string): number
    local s = string.lower(name)
    s = string.gsub(s, "^the%s+", "")
    s = string.gsub(s, "^an?%s+", "")
    local b = string.byte(s, string.find(s, "%w") or 1) or 0
    return if b >= 97 and b <= 122 then b - 96 else 27
end
local function letter_text(it: any): string -- what the letters at the edge go by
    local by = sorted_by()
    return if by == "artist" then it.sub or "" elseif by == "album" then it.album or "" else it.name
end
local function sort_rows()
    local by = sorted_by()
    local function plain(s: string): string
        s = string.gsub(string.lower(s), "^the%s+", "")
        s = string.gsub(s, "^an?%s+", "")
        s = string.gsub(s, "^[^%w\128-\255]+", "")
        return if string.find(s, "^%a") then s else "~" .. s -- names without a letter come last
    end
    for i, it in ipairs(rows) do
        it.n = it.n or i
        it.key = if by == "order" then "" elseif by == "added" then it.added or "" else plain(letter_text(it))
    end
    table.sort(rows, function(a, b)
        if a.key ~= b.key then
            if by == "added" then return a.key > b.key end -- the newest first
            return a.key < b.key
        end
        return a.n < b.n
    end)
end
local function index_letters()
    letter_first = {}
    for i, it in ipairs(rows) do
        local l = letter_of(letter_text(it))
        if letter_first[l] == nil then letter_first[l] = i end
    end
end
local function go_letter(l: number)
    letter = l
    for k = l, 27 do
        if letter_first[k] then sel = letter_first[k] return end
    end
    for k = l, 1, -1 do
        if letter_first[k] then sel = letter_first[k] return end
    end
end
on("apple:list", function(p)
    if p.kind == "search" then
        if p.id ~= asked then return end -- typed on since
        found, found_sel, searching, art_for = p.items or {}, 1, false, ""
        in_found = (go_found or in_found) and #found > 0
        go_found = false
        return
    end
    if screen ~= "results" or list_kind ~= p.kind or list_id ~= (p.id or "") then return end
    local was = rows[sel]
    rows = p.items or {}
    if p.page then page, list_name = p.page, p.page.name or list_name end
    list_total, list_done = p.total or #rows, p.done ~= false
    loading = false
    if sort_of[list_kind] then sort_rows() end
    if was and sel > 1 then -- more songs came in: stay on the same one
        for i, it in ipairs(rows) do
            if it.uri == was.uri and it.name == was.name then sel = i break end
        end
    end
    sel = math.clamp(sel, 1, math.max(1, #rows))
    index_letters()
    art_for = ""
end)
on("apple:known", function(p)
    if sheet and sheet.title == p.title and sheet.artist == p.artist then sheet.know(p.library, p.favorite) end
end)
on("apple:marked", function(p)
    loading = false
    if p.title == st.title then st.favorite, poll_left = p.favorite, 0 end
    for i = #rows, 1, -1 do
        local it = rows[i]
        if it.name == p.title and (it.uri == p.row or string.find(p.artist, it.sub or "", 1, true) == 1) then
            if not p.library and list_kind == "library" then
                table.remove(rows, i)
                list_total = math.max(0, list_total - 1)
                if sel > i or sel > #rows then sel = math.max(1, sel - 1) end
            else it.fav = p.favorite end
        end
    end
    index_letters()
    say(if p.what == "add" then "Added to Library" elseif p.what == "remove" then "Removed from Library"
        elseif p.what == "favorite" then "Added to Favorites" else "Removed from Favorites")
end)
on("apple:sync", function(p) sync_text = p.text or "" end)
on("apple:art", function(p) art[p.key] = p.file end)
-- Check the live receiver even if a parked car can still be heard.
local function request_audio(): string
    local result = tune(true)
    if result == 0 then say("Get in a car or put on headphones")
    elseif result == 2 then say("Apple Music radio unavailable") end
    if result == 3 then return "active" end
    if result == 1 then return "tuning" end
    return "blocked"
end
on("apple:played", function()
    loading = false
    if screen == "results" then from_list = #rows > 0 elseif screen ~= "player" then from_list = false end
    screen, focus, poll_left = "player", PLAY, 0
end)
on("apple:state", function(p: any)
    local prev_vol = st.volume or 85
    st = p
    for _, k in { "title", "artist", "cover", "backdrop", "thumb" } do st[k] = p[k] or "" end
    for _, k in { "progress_ms", "duration_ms", "repeat_mode" } do st[k] = p[k] or 0 end
    st.volume = if p.volume ~= nil then p.volume else prev_vol
    st_at = clock
end)
on("apple:error", function(p)
    loading, searching, go_found = false, false, false
    say(p.message or "Control unavailable")
end)

-- ---------------------------------------------------------------- input --

local keys={}
local vk={ENTER=13,TAB=9,SPACE=32,BACKSPACE=8,ESCAPE=27,LEFT=37,UP=38,RIGHT=39,DOWN=40,
    A=195,B=196,X=197,Y=198,DPAD_UP=203,DPAD_DOWN=204,DPAD_LEFT=205,DPAD_RIGHT=206,L1=200,R1=199}
local function hit(k) return keys[vk[k] or k]==true end
local function pressed(k,p) return hit(k) or hit(p) end
-- repeats (set by the .asi): how many rows a held direction moves this frame, 0 for a fresh press
local nav_at = 0
local function slow_repeat(): boolean -- everywhere but in the lists: at most 8 a second
    if (repeats or 0) > 0 and clock - nav_at < 0.12 then return false end
    nav_at = clock
    return true
end
local function set_query(q: string)
    if q == query then return end
    query, typed_at, in_found, go_found = q, clock, false, false
    if q == "" then found, asked, searching = {}, "", false end
end
local function type_char(ch: string) if #query < MAX_QUERY then set_query(query .. ch) end end
local function open_list(kind: string, id: string, name: string)
    rows, sel, loading, screen, from_list = {}, 1, true, "results", false
    list_kind, list_id, list_name, list_total, list_done = kind, id, name, 0, false
    picking, letter, letter_first = false, 1, {}
end
local function search_key(): string
    return query .. "\31" .. SEARCH_FILTERS[search_filter][1]
end
local function ask()
    if string.find(query, "%w") == nil then return end
    local filt = SEARCH_FILTERS[search_filter][1]
    asked, searching = query .. "\31" .. filt, true
    cmd("search", query, filt)
end
-- Results come while typing, once it pauses (Apple allows about 20 searches a minute).
local function search_as_typed()
    if screen == "search" and search_key() ~= asked and #query >= 2 and clock - typed_at > 0.55 then ask() end
end
local function submit_search()
    if search_key() == asked and not searching then
        in_found = #found > 0
        if #found == 0 then ask() end
        return
    end
    go_found = true
    if search_key() ~= asked then ask() end
end
local function return_to_list(): boolean
    if not from_list or #rows == 0 then return false end
    from_list = false
    screen, picking, art_for = "results", false, ""
    sel = math.clamp(sel, 1, #rows)
    if not list_done then cmd("list", list_kind, list_id) end
    return true
end
-- One step back. The Library is the main page: from there back leaves the app for the phone's home screen.
local function back()
    if screen == "results" then
        if list_kind == "playlist" then
            open_list("playlists", "", "Playlists")
            cmd("list", "playlists")
        elseif list_kind == "catalog" and #trail > 0 then
            local t = table.remove(trail)
            screen, in_found, picking, loading, page = t.screen, t.in_found, false, false, t.page
            rows, sel, list_kind, list_id, list_name = t.rows, t.sel, t.kind, t.id, t.name
            list_total, list_done, art_for, from_list = t.total, t.done, "", t.from_list == true
            index_letters()
            -- it was still being read: its songs no longer came here, so ask again
            if screen == "results" and not list_done then cmd("list", list_kind, list_id) end
        else screen = "library" end
    elseif screen == "search" and in_found then in_found = false
    elseif screen == "library" then visible = false
    elseif screen == "player" and return_to_list() then return
    else screen = "library" end
end
-- An album's or artist's page; back returns to where it was opened. `id` can be empty: it is then found by the song.
local function open_page(kind: string, id: string, name: string, title: string, artist: string)
    local from = if screen == "player" then "Now Playing" elseif screen == "search" then "Search" else list_name
    table.insert(trail, { screen = screen, in_found = in_found, rows = rows, sel = sel, kind = list_kind, id = list_id,
        name = list_name, total = list_total, done = list_done, page = page, from = from, from_list = from_list })
    local key = kind .. "\31" .. id .. "\31" .. title .. "\31" .. artist
    open_list("catalog", key, name)
    page = { type = kind, name = name, sub = "", more = "" }
    cmd("page", key)
end
local function switch_tab(d: number)
    trail, from_list = {}, false
    local at = if screen == "player" then 1 elseif screen == "search" then 3 else 2
    screen = TABS[(at - 1 + d) % 3 + 1][1]
    if screen == "player" then focus = PLAY end
end

local function open_sheet(title: string, artist: string, mode: string, uri: string?, kind: string?, at: number?, can_refresh: boolean?, it: any)
    local items: { any } = { { id = "station", label = "Create Station", sub = "Go to " .. title .. " Radio" } }
    local here = if screen == "results" and list_kind == "catalog" and page then page.type else ""
    local who = string.match(artist, "^(.-) \u{2014} ") or artist
    if here ~= "album" then table.insert(items, { id = "album", label = "Go to Album", sub = string.match(artist, " \u{2014} (.+)$") or "See all its songs" }) end
    if here ~= "artist" then table.insert(items, { id = "artist", label = "Go to Artist", sub = who }) end
    table.insert(items, { id = "library", label = "Add to Library", sub = "" })
    table.insert(items, { id = "favorite", label = "Favorite", sub = "" })
    if can_refresh then table.insert(items, { id = "refresh", label = "Refresh List", sub = "Reload from Apple Music" }) end
    table.insert(items, { id = "cancel", label = "Cancel", sub = "" })
    sheet = { title = title, artist = artist or "", mode = mode, uri = uri or "", kind = kind or "", at = at or 0, items = items, sel = 1,
        album_id = if it and it.kind == "song" then string.match(it.uri or "", "^(%d+)/") or "" else "", artist_id = if it then it.artist or "" else "", who = who,
        from = if mode == "stationat" then "row" elseif screen == "player" then "now" else "song", time = if it then it.time or "" else "", album = if it then it.album or "" else "" }
    local s = sheet
    s.know = function(library: boolean?, favorite: boolean?)
        s.library, s.favorite = library == true or kind == "library", favorite == true
        for _, x in ipairs(items) do
            if x.id == "library" then x.label, x.sub = if s.library then "Remove from Library" else "Add to Library", if s.library then "It is in your library" else ""
            elseif x.id == "favorite" then x.label = if s.favorite then "Undo Favorite" else "Favorite" end
        end
    end
    s.know(kind == "library", if it then it.fav else false)
    cmd("known", title, artist)
end
local function mark(what: string, title: string, artist: string, from: string, cur: any)
    if loading then return end
    loading = true
    say(if what == "add" then "Adding..." elseif what == "remove" then "Removing..." else "Asking Apple Music...")
    cmd("mark", table.concat({ what, title, artist, from, cur.uri or "", cur.kind or "", list_id, tostring(cur.at or 0), cur.time or "", cur.album or "" }, "\31"))
end
local function open_sort()
    local items: { any } = {}
    for _, k in { "order", "title", "artist", "album", "added" } do
        if k ~= "order" or list_kind == "playlist" then table.insert(items, { id = "sort", by = k, label = SORTS[k], sub = "" }) end
    end
    table.insert(items, { id = "cancel", label = "Cancel", sub = "" })
    sheet = { title = "Sort Songs", artist = list_name, items = items, sel = 1, know = function() end }
    for i, x in ipairs(items) do
        if x.by == sorted_by() then sheet.sel = i end
    end
end
local function sort_by(by: string)
    if by == "added" then
        local dated = false
        for _, it in ipairs(rows) do dated = dated or (it.added or "") ~= "" end
        if not dated then say("Turn on the Date Added column in Apple Music") return end
    end
    local was = rows[sel]
    sort_of[list_kind] = by
    if list_kind == "library" then cmd("sort", by) end
    sort_rows()
    index_letters()
    sel, art_for = 1, ""
    if was and by ~= "added" then sel = table.find(rows, was) or 1 end
end

local function handle_sheet(up, down, ok)
    if pressed("BACKSPACE", "B") or hit("ESCAPE") or hit("X") then sheet = nil return end
    if (up or down) and slow_repeat() then sheet.sel = math.clamp(sheet.sel + (if down then 1 else -1), 1, #sheet.items) end
    if not ok then return end
    local item = sheet.items[sheet.sel]
    local cur = sheet
    sheet = nil
    if item.id == "station" then
        if loading then return end
        if request_audio() == "blocked" then return end
        loading = true
        say("Starting " .. cur.title .. " Radio")
        if cur.mode == "stationat" then
            cmd("stationat", cur.uri, cur.kind .. "|" .. list_id .. "|" .. (cur.at or 0) .. "|" .. cur.title .. "\31" .. cur.artist)
        else
            cmd("station", cur.title, cur.artist)
        end
    elseif item.id == "sort" then sort_by(item.by)
    elseif item.id == "library" and cur.library then -- it goes from all the person's devices: asked once more
        cur.items = { { id = "remove", label = "Remove from Library", sub = "From all your devices" }, { id = "cancel", label = "Cancel", sub = "" } }
        cur.sel, cur.know = 2, function() end
        sheet = cur
    elseif item.id == "library" then mark("add", cur.title, cur.artist, cur.from, cur)
    elseif item.id == "remove" then mark("remove", cur.title, cur.artist, cur.from, cur)
    elseif item.id == "favorite" then mark(if cur.favorite then "unfavorite" else "favorite", cur.title, cur.artist, cur.from, cur)
    elseif item.id == "album" then open_page("album", cur.album_id, "Album", cur.title, cur.artist)
    elseif item.id == "artist" then open_page("artist", cur.artist_id, cur.who, cur.title, cur.artist)
    elseif item.id == "refresh" then
        local kind = list_kind
        open_list(kind, list_id, list_name)
        cmd("list", kind .. "!", list_id)
    end
end

local function set_search_filter(d: number)
    search_filter = ((search_filter - 1 + d) % #SEARCH_FILTERS) + 1
    if string.find(query, "%w") ~= nil then
        go_found = in_found
        ask()
    end
end

local function handle_search(up, down, left, right)
    if in_found then
        if (left or right) and slow_repeat() then
            set_search_filter(if right then 1 else -1)
            return
        end
        local it = found[found_sel]
        if (hit("SPACE") or hit("Y")) and it and not loading then
            if it.kind == "album" or it.kind == "artist" then
                say("Open " .. it.name .. " to pick a song")
            else
                open_sheet(it.name, it.sub or "", "station", nil, nil, nil, false, it)
            end
            return
        end
        if pressed("ENTER", "A") and it and not loading then
            if it.kind == "album" then
                open_page("album", it.uri, it.name, "", "")
                return
            elseif it.kind == "artist" then
                open_page("artist", it.uri, it.name, "", "")
                return
            end
            if request_audio() == "blocked" then return end
            loading = true
            say("Starting " .. it.name)
            cmd("open", it.name, it.sub)
            return
        end
        if hit("BACKSPACE") or hit("X") or hit("ESCAPE") or hit("B") then in_found = false return end
        local step = math.max(1, repeats or 0)
        if up then found_sel = math.max(1, found_sel - step) end
        if down then
            if found_sel == #found and (repeats or 0) == 0 then in_found = false else found_sel = math.min(#found, found_sel + step) end
        end
        return
    end
    for v = 0x41, 0x5A do if hit(v) then type_char(string.char(v + 32)) end end
    for v = 0x30, 0x39 do if hit(v) then type_char(string.char(v)) end end
    for v = 0x60, 0x69 do if hit(v) then type_char(string.char(v - 0x30)) end end
    if hit("SPACE") then type_char(" ") end
    if hit("BACKSPACE") or hit("X") then set_query(string.sub(query, 1, -2)) return end
    if hit("ENTER") or hit("Y") then submit_search() return end
    if hit("ESCAPE") or hit("B") then back() return end
    if (up or down or left or right) and not slow_repeat() then return end
    if up and ky == 1 then
        if #found > 0 and (repeats or 0) == 0 then in_found, found_sel = true, 1 end
        return
    end
    if up or down then
        local old = KEYS[ky][kx]
        local centre = old[2] + old[3] / 2
        ky = math.clamp(ky + (if down then 1 else -1), 1, #KEYS)
        local best = 1e9
        for c, k in ipairs(KEYS[ky]) do
            local d = math.abs(k[2] + k[3] / 2 - centre)
            if d < best then best, kx = d, c end
        end
    end
    if left then kx = if kx > 1 then kx - 1 else #KEYS[ky] end
    if right then kx = if kx < #KEYS[ky] then kx + 1 else 1 end
    if hit("A") then
        local k = KEYS[ky][kx][1]
        if k == "search" then submit_search()
        elseif k == "<-" then set_query(string.sub(query, 1, -2))
        else type_char(if k == "space" then " " else k) end
    end
end

local function handle_results(up, down, left, right, ok)
    if not picking and sort_of[list_kind] and #rows > 0 and (hit("TAB") or (pad_held and hit("X"))) then open_sort() return end
    if picking then
        if (up or down) and slow_repeat() then go_letter(math.clamp(letter + (if down then 1 else -1), 1, 27)) end
        if ok or left or (right and (repeats or 0) == 0) or pressed("BACKSPACE", "B") or hit("ESCAPE") or hit("X") then picking = false end
        return
    end
    if pressed("BACKSPACE", "B") or hit("ESCAPE") or hit("X") then back() return end
    local step = math.max(1, repeats or 0)
    if up then sel = math.max(1, sel - step) end
    if down then sel = math.max(1, math.min(#rows, sel + step)) end
    local it = rows[sel]
    if has_letters() then
        if right and (repeats or 0) == 0 then
            picking, letter = true, if it then letter_of(letter_text(it)) else 1
            return
        end
        for v = 0x41, 0x5A do if hit(v) then go_letter(v - 64) end end
    elseif right and (repeats or 0) == 0 and it and list_kind ~= "playlists" and list_kind ~= "local" and it.kind ~= "album" then
        if list_kind == "catalog" then
            open_sheet(it.name, it.sub or "", "station", nil, nil, nil, false, it)
        else
            open_sheet(it.name, it.sub or "", "stationat", it.uri, list_kind, it.at or 0, true)
        end
        return
    end
    if (hit("SPACE") or hit("Y")) and list_kind ~= "local" then
        if it and list_kind == "catalog" then
            if it.kind ~= "album" then open_sheet(it.name, it.sub or "", "station", nil, nil, nil, false, it) end
        elseif it and list_kind ~= "playlists" then
            open_sheet(it.name, it.sub or "", "stationat", it.uri, list_kind, it.at or 0, true)
        elseif hit("Y") and list_kind ~= "catalog" then
            local kind = list_kind
            open_list(kind, list_id, list_name)
            cmd("list", kind .. "!", list_id)
        end
        return
    end
    if not ok or loading or it == nil then return end
    if list_kind == "local" then
        set_query(string.sub(string.gsub(it.name .. " " .. it.sub, "[^a-zA-Z0-9 ]", " "), 1, MAX_QUERY))
        screen = "search"
    elseif list_kind == "playlists" then
        open_list("playlist", it.uri, it.name)
        cmd("list", "playlist", it.uri)
    elseif it.kind == "album" then open_page("album", it.uri, it.name, "", "")
    elseif list_kind == "catalog" then
        if request_audio() == "blocked" then return end
        loading = true
        say("Starting " .. it.name)
        cmd("open", it.name, it.sub)
    else
        if request_audio() == "blocked" then return end
        loading = true
        say("Starting " .. it.name)
        cmd("play", it.uri, list_kind .. "|" .. list_id .. "|" .. (it.at or 0) .. "|" .. it.name .. "\31" .. (it.sub or ""))
    end
end

local function step_volume(delta: number)
    local next_v = math.clamp((st.volume or 85) + delta, 0, 100)
    st.volume = next_v
    cmd("volume", tostring(next_v))
    say(if next_v == 0 then "Volume Muted" else "Volume " .. math.floor(next_v + 0.5) .. "%")
end

local DOWN_TO = { [MORE] = PLAY, [STAR] = PLAY, [PREV] = VOL, [PLAY] = VOL, [NEXT] = VOL, [VOL] = RADIO }
local UP_TO = { [PREV] = MORE, [PLAY] = MORE, [NEXT] = MORE, [VOL] = PLAY, [SHUFFLE] = VOL, [RADIO] = VOL, [REPEAT] = VOL, [LIST] = VOL }
local function handle_player(up, down, left, right, ok)
    if pressed("BACKSPACE", "B") or hit("ESCAPE") or hit("X") then back() return end
    if hit(0xBB) or hit(0x6B) then step_volume(5) return end
    if hit(0xBD) or hit(0x6D) then step_volume(-5) return end
    if hit("SPACE") or hit("Y") then
        if st.apple and st.title ~= "" then open_sheet(st.title, st.artist or "", "station") else say("Nothing playing") end
        return
    end
    if (up or down or left or right) and slow_repeat() then
        if focus == VOL and (left or right) then
            step_volume(if right then 5 else -5)
            return
        end
        if left and (repeats or 0) == 0 and (focus == PREV or focus == SHUFFLE or focus == STAR) and return_to_list() then
            return
        end
        if focus == MORE and left then focus = STAR return end
        if focus == STAR and right then focus = MORE return end
        if left and focus ~= STAR and focus ~= PREV and focus ~= SHUFFLE and focus ~= MORE and focus ~= VOL then focus -= 1 end
        if right and focus ~= NEXT and focus ~= LIST and focus ~= MORE and focus ~= VOL then focus += 1 end
        if down then focus = DOWN_TO[focus] or focus end
        if up then focus = UP_TO[focus] or focus end
    end
    if not ok then return end
    if focus == VOL then
        step_volume(if (st.volume or 70) == 0 then 70 else -100)
    elseif focus == MORE then
        if st.apple and st.title ~= "" then open_sheet(st.title, st.artist or "", "station") else say("Nothing playing") end
    elseif focus == STAR then
        if st.apple and st.title ~= "" then mark(if st.favorite then "unfavorite" else "favorite", st.title, st.artist or "", "now", {}) else say("Nothing playing") end
    elseif focus == LIST then from_list = false screen = "library"
    elseif focus == RADIO then
        local done = tune(not st.routed)
        if done == 0 then say("Get in a car or use headphones first")
        elseif done == 2 then say("Use the radio wheel for this") end
        poll_left = 0.6
    elseif focus == PLAY then
        if st.playing then cmd("pause")
        elseif request_audio() == "active" then cmd("resume") end
        poll_left = 0.4
    elseif focus == PREV or focus == NEXT then
        if request_audio() ~= "blocked" then cmd(if focus == PREV then "prev" else "next") end
    else cmd(if focus == SHUFFLE then "shuffle" else "repeat") end
end

local function handle_input()
    local up, down = pressed("UP", "DPAD_UP"), pressed("DOWN", "DPAD_DOWN")
    local left, right = pressed("LEFT", "DPAD_LEFT"), pressed("RIGHT", "DPAD_RIGHT")
    local l1, r1 = hit("L1"), hit("R1")
    if pad_held then
        if l1 or r1 then switch_tab(if r1 then 1 else -1) return end
    elseif screen == "player" or screen == "search" then left, right = left or l1, right or r1
    else up, down = up or l1, down or r1 end
    local ok = pressed("ENTER", "A")
    if sheet then handle_sheet(up, down, ok) return end
    if screen == "search" then handle_search(up, down, left, right)
    elseif screen == "results" then handle_results(up, down, left, right, ok)
    elseif screen == "library" then
        if pressed("BACKSPACE", "B") or hit("ESCAPE") or hit("X") then back() return end
        if (up or down) and slow_repeat() then lib_sel = math.clamp(lib_sel + (if down then 1 else -1), 1, #library) end
        if ok then
            local it = library[lib_sel]
            if it.kind == "search" then screen = "search"
            elseif it.kind == "sync" then
                sync_text = "Checking Apple Music..."
                cmd("sync")
            else
                open_list(it.kind, "", it.name)
                cmd("list", it.kind)
            end
        end
    else handle_player(up, down, left, right, ok) end
end

-- Covers are asked for once the list rests, for the rows on screen and the ones after them.
local function want_covers()
    local from = if screen == "search" then found else rows
    if screen ~= "search" and (screen ~= "results" or list_kind == "playlists" or list_kind == "local") or shown_last == 0 then return end
    local now = screen .. list_kind .. list_id .. asked .. shown_first .. "/" .. #from
    if now ~= art_for then
        art_for, art_at = now, clock + 0.35
        return
    end
    if art_at == 0 or clock < art_at then return end
    art_at = 0
    local parts = {}
    for i = shown_first, math.min(#from, shown_last + 6) do
        local it = from[i]
        if it and it.art == nil and art[art_key(it)] == nil then
            table.insert(parts, it.name .. "\31" .. (it.sub or "") .. "\31" .. (it.pic or ""))
        end
    end
    if #parts > 0 then cmd("art", table.concat(parts, "\30")) end
end

local function draw_sheet(X: number, Y: number, H: number)
    local u = unit
    rect(X, Y, 512 * u, H * u, { 0, 0, 0, 0.56 })
    local row_h = 68
    local sh = 86 + #sheet.items * row_h + 14
    local top = H - sh - 18
    rect(X + 16 * u, Y + top * u, 480 * u, sh * u, CARD, 22 * u)
    text(X + 40 * u, Y + (top + 16) * u, fit(sheet.title, BODY, 432 * u), TEXT, BODY)
    text(X + 40 * u, Y + (top + 48) * u, fit(sheet.artist, SMALL, 432 * u), GREY, SMALL)
    rect(X + 32 * u, Y + (top + 82) * u, 448 * u, 1 * u, HAIR)
    for i, it in ipairs(sheet.items) do
        local ry = top + 86 + (i - 1) * row_h
        local on = i == sheet.sel
        if on then rect(X + 26 * u, Y + (ry + 4) * u, 460 * u, (row_h - 8) * u, SEL, 14 * u) end
        if it.id == "cancel" then
            text(X + 256 * u, Y + (ry + 18) * u, it.label, PINK, BODY, 1)
        else
            if it.id == "station" then icon_radio(X + 58 * u, Y + (ry + 34) * u, 32 * u, PINK)
            elseif it.id == "album" then icon_note(X + 58 * u, Y + (ry + 34) * u, 30 * u, PINK)
            elseif it.id == "artist" then icon_person(X + 58 * u, Y + (ry + 34) * u, 30 * u, PINK)
            elseif it.id == "library" or it.id == "remove" then
                rect(X + 46 * u, Y + (ry + 32.5) * u, 24 * u, 3 * u, PINK, 1.5 * u)
                if not sheet.library then rect(X + 56.5 * u, Y + (ry + 22) * u, 3 * u, 24 * u, PINK, 1.5 * u) end
            elseif it.id == "favorite" then icon_star(X + 58 * u, Y + (ry + 34) * u, 30 * u, PINK, sheet.favorite == true)
            elseif it.id == "refresh" then icon_sync(X + 58 * u, Y + (ry + 34) * u, 28 * u, SOFT) end
            text(X + 92 * u, Y + (ry + (if it.sub == "" then 18 else 10)) * u, it.label, if it.id == "sort" and it.by == sorted_by() then PINK else TEXT, BODY)
            if it.sub ~= "" then text(X + 92 * u, Y + (ry + 39) * u, fit(it.sub, SMALL, 376 * u), GREY, SMALL) end
        end
        if i < #sheet.items and not on and i + 1 ~= sheet.sel then
            rect(X + 40 * u, Y + (ry + row_h - 1) * u, 432 * u, 1 * u, HAIR)
        end
    end
end

local function draw_app(X: number, Y: number, W: number, Hpx: number, round: number)
    unit = W / 512
    local H = Hpx / unit
    rect(X, Y, W, Hpx, BG, round)
    if screen == "search" then draw_search(X, Y, H)
    elseif screen == "library" then draw_library(X, Y, H)
    elseif screen == "results" then draw_results(X, Y, H)
    else draw_player(X, Y, H) end
    if sheet then draw_sheet(X, Y, H) end
    if toast_left > 0 then
        local u = unit
        local s = fit(toast, SMALL, 440 * u)
        local w = measure(s, SMALL) + 44 * u
        rect(X + (W - w) / 2, Y + 14 * u, w, 46 * u, TOAST_BG, 23 * u)
        text(X + W / 2, Y + 23 * u, s, TEXT, SMALL, 1)
    end
end

local fonts_known,live,on_air=false,false,false
local sent,sent_keys="",-1
local hello_at,paint_at,keep_at,opened=0,0,0,0
local tileOpen=false
local function to_phone(p)
    glass_send(if p.hello then "hello" elseif p.draw then "draw" elseif p.keep then "keep" else "off",p.keys or 0,p.draw or {})
end
local function keys_to_keep() return if screen=="search" or screen=="results" then 7 else 5 end
local function wants_phone() return tileOpen end
on("glass", function(p: any)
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

end)
local function update_phone()
    if not fonts_known and clock >= hello_at then
        hello_at = clock + 2
        to_phone({ hello = true })
    end
    if not visible or not tileOpen then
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

day=false -- set by the .asi from the game's clock
back_held=false -- set by the .asi for the frame in which back has been down long enough
wheel_volume=nil -- set by the .asi while the right stick changes the volume in the radio wheel
local volume_until=0
local function draw_volume()
    unit=1
    rect(760,64,400,76,{0.07,0.07,0.07,0.94},24)
    text(790,74,"Apple Music",WHITE,SMALL)
    text(1130,74,math.floor(st.volume or 0).."%",WHITE,SMALL,2)
    rect(790,112,340,8,{1,1,1,0.24},4)
    local w=340*(st.volume or 0)/100
    if w>=1 then rect(790,112,w,8,PINK,4) end
end
local guard=0
function frame(dt,focusTile,closed,launch,phoneOpen)
    clock+=dt
    if day~=theme_day then set_theme(day==true) end
    if saved_sort then
        if SORTS[saved_sort] and saved_sort~="order" then sort_of.library=saved_sort end
        saved_sort=nil
    end
    toast_left=math.max(0,toast_left-dt)
    if tileOpen and closed and not launch then visible=false end
    if not visible and (hit(250) or launch or (focusTile and (pressed("ENTER","A") or hit("SPACE")))) then
        visible=not visible
        tileOpen=focusTile or launch or phoneOpen
        opened=clock
        guard=if tileOpen then clock+0.20 else clock
        screen="player" focus=PLAY poll_left=0 toast_left=0 picking=false in_found=false sheet=nil trail={} from_list=false
    elseif visible and back_held then -- held down: out of the app from any page (the .asi then lets the phone have it)
        visible=false sheet=nil
    elseif visible and hit(250) then
        visible=false sheet=nil
    elseif visible and not (clock<guard and (launch or pressed("ENTER","A"))) then handle_input() end
    if visible and phoneOpen and not tileOpen then tileOpen=true opened=clock end
    update_phone()
    if wheel_volume then
        st.volume,volume_until,wheel_volume=wheel_volume,clock+1.2,nil
    end
    if not visible and clock<volume_until then draw_volume() end
    if visible then
        search_as_typed()
        want_covers()
        poll_left-=dt
        if poll_left<=0 then cmd("state") poll_left=POLL_SECONDS end
        if not tileOpen or (not live and clock-opened>1.5) then
            local x=if tileOpen then 886 else 761
            rect(x-8,142,414,796,{0.025,0.025,0.035,0.99},36)
            draw_app(x,150,398,780,28)
        end
    elseif focusTile then
        unit=1
        rect(742,852,436,68,{0.07,0.07,0.07,0.98},24)
        image(LOGO,754,861,50,50,1)
        text(988,871,"Apple Music    /    Cross or Enter",WHITE,SMALL,1)
    end
    table.clear(keys)
    return visible
end
function key(k) keys[k]=true end
