#![allow(non_snake_case)]
use std::ffi::CStr;
type Key=extern "C" fn(u32,u16,u8,i32,i32,i32,i32);
type Watch=unsafe extern "C" fn(u64,*const u64,i32,*const u64);
static mut MAIN:Option<extern "C" fn()>=None;
static mut KEY:Option<Key>=None;
static mut WATCH:Option<Watch>=None;
static mut ID:u32=0;
static mut N:usize=0;
static mut CMDS:Vec<String>=vec![];
static mut TEX:Vec<String>=vec![];
static mut LABELS:Vec<String>=vec![];
static mut BLOCK:bool=false;
static mut PAD:u16=0;
#[no_mangle]unsafe extern "C" fn scriptRegister(_:usize,f:extern "C" fn()){MAIN=Some(f)}
#[no_mangle]extern "C" fn scriptUnregister(_:usize){}
#[no_mangle]unsafe extern "C" fn keyboardHandlerRegister(f:Key){KEY=Some(f)}
#[no_mangle]extern "C" fn keyboardHandlerUnregister(_:Key){}
#[no_mangle]extern "C" fn unloadHandlerRegister(_:usize,_:usize){}
#[no_mangle]unsafe extern "C" fn nativeWatch(_:u64,f:Watch)->i32{WATCH=Some(f);1}
#[no_mangle]unsafe extern "C" fn phoneAppAdd(id:u32,icon:u64)->i32{assert_eq!(icon,0x7F76BAFA77B67264);ID=id;1}
#[no_mangle]extern "C" fn phoneAppShown(_:u32)->i32{1}
#[no_mangle]unsafe extern "C" fn getPadState(out:*mut u16)->i32{if std::env::var("TEST_PAD").is_ok()&&N==0{*out=0x301;return 1}*out=PAD;(PAD!=0) as i32}
#[no_mangle]unsafe extern "C" fn blockGameInput(i:u32){BLOCK=i==3}
#[no_mangle]unsafe extern "C" fn drawRect(x:f32,y:f32,w:f32,h:f32,c:u32){CMDS.push(format!("r\t{x}\t{y}\t{w}\t{h}\t{c:08x}"))}
#[no_mangle]unsafe extern "C" fn drawPoly(p:*const f32,n:i32,c:u32){let v:Vec<String>=std::slice::from_raw_parts(p,n as usize*2).iter().map(|f|f.to_string()).collect();CMDS.push(format!("p\t{c:08x}\t{}",v.join("\t")))}
#[no_mangle]unsafe extern "C" fn drawLine(x:f32,y:f32,u:f32,v:f32,w:f32,c:u32){CMDS.push(format!("l\t{x}\t{y}\t{u}\t{v}\t{w}\t{c:08x}"))}
#[no_mangle]unsafe extern "C" fn drawText(s:*const i8,x:f32,y:f32,z:f32,c:u32,a:i32){CMDS.push(format!("t\t{x}\t{y}\t{z}\t{c:08x}\t{a}\t{}",CStr::from_ptr(s).to_string_lossy()));LABELS.push(CStr::from_ptr(s).to_string_lossy().into())}
#[no_mangle]unsafe extern "C" fn getTextWidth(s:*const i8,f:f32)->f32{CStr::from_ptr(s).to_string_lossy().chars().count() as f32*f*0.29}
#[no_mangle]unsafe extern "C" fn createTexture(p:*const i8)->i32{let f=CStr::from_ptr(p).to_string_lossy().into_owned();if !std::path::Path::new(&f).is_file(){return -1}TEX.push(f);TEX.len() as i32-1}
#[no_mangle]extern "C" fn releaseTexture(_:i32){}
#[no_mangle]unsafe extern "C" fn drawImage(t:i32,x:f32,y:f32,w:f32,h:f32,_:f32){CMDS.push(format!("i\t{x}\t{y}\t{w}\t{h}\t{}",TEX[t as usize]))}
#[no_mangle]unsafe extern "C" fn logLine(s:*const i8){println!("{}",CStr::from_ptr(s).to_string_lossy())}
#[no_mangle]unsafe extern "C" fn showNotification(s:*const i8){logLine(s)}
#[no_mangle]extern "C" fn nativePush64(_:u64){}
#[no_mangle]extern "C" fn nativeInit(_:u64){}
#[no_mangle]unsafe extern "C" fn nativeCall()->*const u64{static mut H:u64=0;H=std::env::var("HOUR").ok().and_then(|h|h.parse().ok()).unwrap_or(22);&raw const H}
#[no_mangle]unsafe extern "C" fn simulate(){MAIN.unwrap()();std::process::exit(2)}
fn hash(s:&str)->u32{let mut h=0u32;for b in s.bytes(){h=h.wrapping_add(b as u32);h=h.wrapping_add(h<<10);h^=h>>6;}h=h.wrapping_add(h<<3);h^=h>>11;h.wrapping_add(h<<15)}
#[no_mangle]unsafe extern "C" fn scriptWait(_:u32){
 let cmds=std::mem::take(&mut CMDS);
 // A script from a file: lines "key <vk>", "hold <vk> <frames>", "wait <label>", "frames <n>", "shot <name>"
 if let Ok(file)=std::env::var("SCRIPT"){
 static mut AT:usize=0; static mut SINCE:usize=0;
 let script=std::fs::read_to_string(&file).unwrap();
 let lines:Vec<&str>=script.lines().map(|l|l.trim()).filter(|l|!l.is_empty()).collect();
 let next=||{AT+=1;SINCE=N+1;};
 match lines.get(AT).map(|l|l.split_once(' ').unwrap_or((l,""))){
  None=>{println!("SCRIPT DONE");std::process::exit(0)}
  Some(("key",k))=>{KEY.unwrap()(k.parse().unwrap(),1,0,0,0,0,0);KEY.unwrap()(k.parse().unwrap(),1,0,0,0,1,1);next()}
  Some(("type",t))=>{let i=N.saturating_sub(SINCE);KEY.unwrap()(t.as_bytes()[i] as u32,1,0,0,0,0,0);if i+1==t.len(){next()}}
  Some(("hold",a))=>{let (k,n)=a.split_once(' ').unwrap();let (k,n):(u32,usize)=(k.parse().unwrap(),n.parse().unwrap());
    if N==SINCE{KEY.unwrap()(k,1,0,0,0,0,0)} if N.saturating_sub(SINCE)>=n{KEY.unwrap()(k,1,0,0,0,1,1);next()}}
  Some(("frames",n))=>if N.saturating_sub(SINCE)>=n.parse().unwrap(){next()},
  Some(("wait",l))=>if LABELS.iter().any(|s|s.contains(l)){next()} else if N.saturating_sub(SINCE)>2600{println!("STUCK waiting for {l}: {LABELS:?}");std::process::exit(5)},
  Some(("say",l))=>{println!("[{l}] {:?}",LABELS.iter().filter(|s|s.len()>1).take(9).collect::<Vec<_>>());next()}
  Some(("pad",b))=>{PAD=b.parse().unwrap();next()}
  Some(("tile",_))=>{let cells=[hash("item_focused") as u64,ID as u64];let args=[hash("cellphone") as u64,cells.as_ptr() as u64];WATCH.unwrap()(0,args.as_ptr(),2,&1);next()}
  Some(("blocked",w))=>{println!("blocked={BLOCK} (want {w})");if BLOCK!=(w=="yes"){std::process::exit(6)}next()}
  Some(("shot",n))=>{std::fs::write(format!("{}/{n}.txt",std::env::var("SHOTS").unwrap()),cmds.join("\n")).unwrap();next()}
  Some(x)=>panic!("{x:?}"),
 }
 LABELS.clear();BLOCK=false;N+=1;std::thread::sleep(std::time::Duration::from_millis(33));return;
 }
 if std::env::var_os("TEST_LIBRARY").is_some(){
 let seq=[119,40,39,39,13,40,13];
 if N<seq.len(){KEY.unwrap()(seq[N],1,0,0,0,0,0)}
 else if LABELS.iter().any(|s|s.starts_with("1 of ")||s.starts_with("Loading ")) && LABELS.len()>=5{
 println!("Desktop reader to ViceHook overlay passed");std::process::exit(0)}
 if N>220 {println!("Reader integration timeout");std::process::exit(4)}
 LABELS.clear();N+=1;std::thread::sleep(std::time::Duration::from_millis(80));return;
 }
 if std::env::var("TEST_PAD").is_ok(){assert!(LABELS.iter().any(|s|s=="Radio Off"||s=="Not Playing"));println!("Controller shortcut OK");std::process::exit(0)}
 if std::env::var("TEST_NATIVE").is_ok(){
   if N==0||N==1 {
    let cells=if N==0{[0x984750E7u64,ID as u64]}else{[0xB841988Cu64,0xE15DE0A1]};
    let args=[0xC44A10D7u64,cells.as_ptr() as u64];WATCH.unwrap()(0,args.as_ptr(),2,&1);
   }
   if N==2{assert!(LABELS.is_empty());assert!(BLOCK)}
   if N==30{println!("Passed native phone selection without side HUD");std::process::exit(0)}
   std::thread::sleep(std::time::Duration::from_millis(35));
   LABELS.clear();N+=1;return
 }
 let steps=[("",119),("Not Playing",40),("Turn Radio On",39),("Repeat Off",39),("Library",13),("Playlists",196),("Not Playing",119),("",0),("Apple Music    /    Cross or Enter",195),("",0),("",0)];
 let (wanted,k)=steps[N];
 if (wanted!=""&&!LABELS.iter().any(|s|s==wanted))||(wanted==""&&LABELS.len()>0)||(!BLOCK&&matches!(N,1..=6|9)){
 println!("failure frame {} {:?}",N,LABELS);std::process::exit(3)}
 if N==7 {std::thread::sleep(std::time::Duration::from_millis(95));} if N==7 || N==9{
 let cells=if N==7{[hash("item_focused") as u64,ID as u64]}else{[hash("item_selected") as u64,hash("temp_exit_screen") as u64]};
 let args=[hash("cellphone") as u64,cells.as_ptr() as u64];WATCH.unwrap()(0,args.as_ptr(),2,&1);
 }
 LABELS.clear();BLOCK=false;
 if k!=0{KEY.unwrap()(k,1,0,0,0,0,0)}
 N+=1;if N==steps.len(){println!("Passed mock ViceHook phone and overlay flow");std::process::exit(0)}
}
