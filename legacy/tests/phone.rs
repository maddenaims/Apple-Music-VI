#[test]
fn phone_flow() -> mlua::Result<()> {
    let lua = mlua::Lua::new();
    lua.load(r#"
    handlers={}
    local function noop() end
    vise={log=noop,events={on=function(k,f) handlers[k]=f end,emit=function(k,p)
        if k=="apple:cmd" then sent=p end
        if k=="spotify:screen" and p.draw then painted=true end
        assert(k~="spotify:cmd")
    end},input={just_pressed=function(k)return k==key end,is_key_down=function()return false end,pad_just_pressed=function()return false end},
    ui=setmetatable({on_hud=function(f)hud=f end,load_font=function()return 1 end,viewport_size=function()return 1920,1080 end,measure_text=function(s)return #s*9 end},{__index=function()return noop end}),
    on_tick=function(f)tick=f end,on_unload=function(f)unload=f end}
    function tap(k) key=k tick(0.06) hud() key=nil end
    "#).exec()?;
    lua.load(include_str!("../scripts/apple_phone.luau")).exec()?;
    lua.load(r#"
    tap("F8") assert(sent.cmd=="state")
    handlers["apple:state"]({apple=true,title="Test",artist="A",routed=true,playing=true,duration_ms=20000})
    tap("ENTER") assert(sent.cmd=="toggle")
    tap("RIGHT") tap("ENTER") assert(sent.cmd=="next")
    tap("RIGHT") tap("ENTER") tap("ENTER") tap(65) tap("ENTER")
    assert(sent.cmd=="search" and sent.q=="a")
    handlers["apple:list"]({kind="search",items={{name="A",sub="B",uri="123"}}})
    tap("ENTER") assert(sent.cmd=="open" and sent.uri=="123")
    tap("BACKSPACE") tap("ESCAPE") tap("DOWN") tap("ENTER") assert(sent.cmd=="library")
    handlers["apple:list"]({kind="library",items={{name="A",sub="B",uri="456"}}})
    tap("ENTER") assert(sent.uri=="456")
    handlers["spotify:glass"]({fonts={regular={},bold={}}})
    vise.gameui={available=function()return true end,picture_load=function()return 1 end,
      phone={app_add=function(id,name)assert(name=="Apple Music")return 2 end,app_poll=function()return 2 end,is_open=function()return true end,app_remove=function()end}}
    tap(nil) assert(painted) unload()
    "#).exec()
}
