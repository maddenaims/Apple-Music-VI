// Artist metadata comes from Windows. No Spotify UI Automation.
pub struct Artists;
impl Artists {
 pub const fn new()->Self{Self}
 pub fn available(&self)->bool{false}
 pub fn read(&mut self,_:&str,_:&str,_:&str)->Option<Vec<String>>{None}
 pub fn local_bar(&mut self,_:&str)->Option<bool>{Some(false)}
 pub fn volume(&mut self)->Option<f64>{None}
}
pub fn join(artists: &[String]) -> String {
    match artists {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} & {last}", rest.join(", ")),
    }
}

