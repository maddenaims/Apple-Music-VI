using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Windows.Automation;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;
using System.Threading;
using System.Runtime.InteropServices;
using A=System.Windows.Automation.AutomationElement;

// Only interact with the Apple Music desktop window. No global input.
class LibraryReader {
 static Condition TypeIs(ControlType t){return new PropertyCondition(A.ControlTypeProperty,t);}
 static Condition Class(string s){return new PropertyCondition(A.ClassNameProperty,s);}
 static CacheRequest Cache(){
   var r=new CacheRequest();
   r.Add(A.BoundingRectangleProperty);r.Add(A.NameProperty); r.Add(A.ClassNameProperty);r.Add(A.AutomationIdProperty);
   r.TreeFilter=Automation.RawViewCondition;
   r.TreeScope=TreeScope.Element|TreeScope.Children;
   return r;
 }
 static string Clean(string s){return Regex.Replace(s??"",@"\s+"," ").Trim();}
 static string Id(string name){
   using(var sha=System.Security.Cryptography.SHA256.Create()){
     return BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(name))).Replace("-","");
   }
 }
 static bool Duration(string s){return Regex.IsMatch(s,@"^(?:\d+:)?\d+:\d\d$");}
 static A[] Groups(A root){
   using(Cache().Activate()){
     return root.FindAll(TreeScope.Descendants,Class("NamedContainerAutomationPeer")).Cast<A>()
       .Where(x=>Regex.IsMatch(x.Cached.Name,@"\b\d+:\d\d\b")||(Lockup(x)&&Array.FindIndex(Texts(x),Duration)>0)).ToArray();
   }
 }
 // Playlist and album pages: title, artist, album, time. The Songs page: title, time, artist, album.
 static bool Lockup(A g){return g.Cached.AutomationId.StartsWith("TrackLockup");}
 static string Album(A g){
   var f=Texts(g);int t=Array.FindIndex(f,Duration);
   return Lockup(g)?(t>2?f[2]:""):(t>0&&t+2<f.Length?f[t+2]:"");
 }
 static string RowId(A row){
   string title,artist,time;var g=Group(row);
   Fields(g,out title,out artist,out time);
   return Id(title+"\u001f"+artist+"\u001f"+Album(g)+"\u001f"+time);
 }
 // From the Date Added column, when the person has it on, as 2026-12-19T23:05. Windows puts invisible marks in the date.
 static string Added(A g){
   var f=Texts(g);int t=Array.FindIndex(f,Duration);
   for(int i=f.Length-1;i>t+1;i--){
     string d=Regex.Replace(f[i].Replace('\u202f',' '),"[\u200e\u200f]","");
     DateTime when;
     if(Regex.IsMatch(d,@"\d+\D+\d+\D+\d+.*\d:\d\d")&&DateTime.TryParse(d,out when))return when.ToString("yyyy-MM-ddTHH:mm",System.Globalization.CultureInfo.InvariantCulture);
   }
   return "";
 }
 static bool Liked(A g){return g.CachedChildren.Cast<A>().Any(x=>x.Cached.ClassName=="Button"&&x.Cached.Name=="Favorite");}
 static bool Fields(A g,out string title,out string artist,out string time){
   var f=Texts(g);int t=Array.FindIndex(f,Duration);
   title=artist=time="";
   if(t<1)return false;
   title=f[0];time=f[t];
   artist=Lockup(g)?(t>1?f[1]:""):(t+1<f.Length?f[t+1]:"");
   return true;
 }
 static A Parent(A a){return TreeWalker.RawViewWalker.GetParent(a);}
 static A[] Nav(A root){
   using(Cache().Activate()){
     return root.FindAll(TreeScope.Descendants,Class("Microsoft.UI.Xaml.Controls.NavigationViewItem")).Cast<A>().ToArray();
   }
 }
 static bool Activate(A a,bool play){
   object pattern;
   if(!play && a.TryGetCurrentPattern(SelectionItemPattern.Pattern,out pattern)){
     ((SelectionItemPattern)pattern).Select();return true;
   }
   if(a.TryGetCurrentPattern(InvokePattern.Pattern,out pattern)){
     ((InvokePattern)pattern).Invoke();return true;
   }
   return false;
 }
 static void Print(object data){Console.WriteLine(new JavaScriptSerializer().Serialize(data));}

 [DllImport("user32.dll")]static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")]static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 [DllImport("user32.dll")]static extern bool SetForegroundWindow(IntPtr h);
 static uint Owner(IntPtr h){uint pid;GetWindowThreadProcessId(h,out pid);return pid;}
 [DllImport("user32.dll")]static extern bool IsIconic(IntPtr h);
 [DllImport("user32.dll")]static extern bool ShowWindow(IntPtr h,int cmd);
 [DllImport("user32.dll")]static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int hh,uint flags);
 [DllImport("user32.dll")]static extern bool AttachThreadInput(uint a,uint b,bool on);
 [DllImport("kernel32.dll")]static extern uint GetCurrentThreadId();
 // Opening a row's menu brings Apple Music to the front. Whatever was in front before (the game) is put back.
 static IntPtr before=IntPtr.Zero; static uint musicPid;
 static void GiveBack(){
   if(before==IntPtr.Zero)return;
   bool log=Environment.GetEnvironmentVariable("AMVI_DEBUG")!=null;
   int steady=0;
   for(int i=0;i<30&&steady<6;i++){ // Apple Music can come to the front once more while its menu closes
     var fg=GetForegroundWindow();
     if(log)Console.Error.WriteLine("front "+fg+" owner "+Owner(fg)+" want "+before);
     if(fg==before){steady++;Thread.Sleep(50);continue;}
     steady=0;
     if(fg!=IntPtr.Zero&&Owner(fg)!=musicPid)return; // the person went elsewhere: leave them there
     bool ok=SetForegroundWindow(before);
     if(GetForegroundWindow()!=before){
       uint pid,me=GetCurrentThreadId(),other=GetWindowThreadProcessId(GetForegroundWindow(),out pid);
       bool at=other!=0&&AttachThreadInput(me,other,true);
       if(at){BringWindowToTop(before);SetForegroundWindow(before);AttachThreadInput(me,other,false);}
       if(log)Console.Error.WriteLine("set "+ok+" attach "+at+" now "+GetForegroundWindow());
     }
     Thread.Sleep(50);
   }
 }
 [DllImport("user32.dll")]static extern bool BringWindowToTop(IntPtr h);
 // While the game is in front, Apple Music's windows (the menu is one of its own) are fully see-through until the job is
 // done, so nothing shows over the game. Always undone: at the end, on an error and on the time limit.
 delegate bool EnumProc(IntPtr h,IntPtr l);
 [DllImport("user32.dll")]static extern bool EnumWindows(EnumProc f,IntPtr l);
 [DllImport("user32.dll",EntryPoint="GetWindowLongPtrW")]static extern IntPtr GetLong(IntPtr h,int i);
 [DllImport("user32.dll",EntryPoint="SetWindowLongPtrW")]static extern IntPtr SetLong(IntPtr h,int i,IntPtr v);
 [DllImport("user32.dll")]static extern bool SetLayeredWindowAttributes(IntPtr h,uint key,byte alpha,uint flags);
 [DllImport("user32.dll")]static extern bool GetLayeredWindowAttributes(IntPtr h,out uint key,out byte alpha,out uint flags);
 const long Layered=0x80000;
 static readonly Dictionary<IntPtr,bool> veiled=new Dictionary<IntPtr,bool>(); // window -> it was layered before
 static volatile bool veiling;
 static Thread veil;
 static void VeilNow(){
   EnumWindows((h,l)=>{
     if(Owner(h)!=musicPid||veiled.ContainsKey(h))return true;
     long ex=GetLong(h,-20).ToInt64();
     uint key,flags;byte alpha;
     if((ex&Layered)!=0&&GetLayeredWindowAttributes(h,out key,out alpha,out flags)&&alpha!=0)return true; // sets its own: left alone
     SetLong(h,-20,new IntPtr(ex|Layered));
     SetLayeredWindowAttributes(h,0,0,2);
     veiled[h]=false;
     return true;
   },IntPtr.Zero);
 }
 static void Veil(){
   uint game;
   if(before==IntPtr.Zero||!uint.TryParse(Environment.GetEnvironmentVariable("AMVI_GAME_PID"),out game)||Owner(before)!=game)return;
   veiling=true;
   lock(veiled)VeilNow();
   veil=new Thread(()=>{while(veiling){lock(veiled)if(veiling)VeilNow();Thread.Sleep(3);}});
   veil.IsBackground=true;veil.Priority=ThreadPriority.Highest;veil.Start();
 }
 static void Unveil(){
   veiling=false;
   lock(veiled){
     foreach(var h in veiled.Keys){
       SetLayeredWindowAttributes(h,0,255,2);
       SetLong(h,-20,new IntPtr(GetLong(h,-20).ToInt64()&~Layered));
     }
     veiled.Clear();
   }
 }
 static string Plain(string s){
   var b=new StringBuilder();
   foreach(char ch in Clean(s).Normalize(NormalizationForm.FormKD).ToLowerInvariant())if(Char.IsLetterOrDigit(ch))b.Append(ch);
   return b.ToString();
 }
 // A plain row activation only selects it. The row's own menu has a Play item, which really starts the song.
 // Nothing but that exact item is ever activated: the same menu also holds Delete from Library.
 static int PlayRow(A root,A row,Process music,string title){
   if(row.Current.ProcessId!=music.Id)return 6;
   object o;
   var more=row.FindAll(TreeScope.Descendants,TypeIs(ControlType.Button)).Cast<A>()
     .FirstOrDefault(x=>x.Current.AutomationId=="MoreButton"||x.Current.Name=="More");
   if(more==null||!more.TryGetCurrentPattern(InvokePattern.Pattern,out o))return 10;
   ((InvokePattern)o).Invoke();
   for(int i=0;i<25;i++){
     Thread.Sleep(80);
     foreach(A item in root.FindAll(TreeScope.Descendants,Class("MenuFlyoutItem"))){
       string name;
       try{name=item.Current.Name;}catch(ElementNotAvailableException){continue;}
       if(!name.StartsWith("Play \u201C")||Plain(name.Substring(5))!=Plain(title))continue;
       if(!item.TryGetCurrentPattern(InvokePattern.Pattern,out o))return 10;
       ((InvokePattern)o).Invoke();
       return 0;
     }
   }
   return 10;
 }
 // ---- Whole lists. Apple Music only makes the rows near the visible part, so the list is scrolled through once and the
 // overlapping pieces are joined. Scrolling needs no focus and works behind the game.
 static A SongList(A root){
   foreach(A l in root.FindAll(TreeScope.Descendants,Class("ListView"))){
     object o;
     if(l.TryGetCurrentPattern(ScrollPattern.Pattern,out o)&&Rows(l).Length>0)return l;
   }
   return null;
 }
 static A[] Rows(A list){
   var r=new CacheRequest();
   r.Add(A.NameProperty);r.Add(A.ClassNameProperty);r.Add(A.AutomationIdProperty);
   r.TreeFilter=Automation.RawViewCondition;r.TreeScope=TreeScope.Subtree;
   using(r.Activate())return list.FindAll(TreeScope.Children,Class("ListViewItem")).Cast<A>()
     .Where(x=>x.CachedChildren.Cast<A>().Any(g=>Array.FindIndex(Texts(g),Duration)>0)).ToArray();
 }
 static A Group(A row){return row.CachedChildren.Cast<A>().First(g=>Array.FindIndex(Texts(g),Duration)>0);}
 static int Count(A list){
   object o;int n=0;
   if(!list.TryGetCurrentPattern(ItemContainerPattern.Pattern,out o))return 0;
   A at=null;
   while(n<20000&&(at=((ItemContainerPattern)o).FindItemByProperty(at,null,null))!=null)n++;
   return n;
 }
 // Scrolls and waits until other rows are there (the same ones again: there was nothing to scroll).
 static A[] RowsAt(A list,ScrollPattern sp,double percent,string was){
   sp.SetScrollPercent(ScrollPattern.NoScroll,Math.Max(0,Math.Min(100,percent)));
   A[] rows=null;string last=null;
   for(int i=0;i<14;i++){
     Thread.Sleep(45);
     rows=Rows(list);
     string sig=rows.Length==0?"":rows[0].Cached.Name+"|"+rows[rows.Length-1].Cached.Name+"|"+rows.Length;
     if(sig!=""&&sig==last&&sig!=was)break;
     last=sig;
   }
   return rows;
 }
 static string Signature(A[] rows){return rows.Length==0?"":rows[0].Cached.Name+"|"+rows[rows.Length-1].Cached.Name+"|"+rows.Length;}
 static int All(A root){
   var list=SongList(root);
   for(int i=0;i<14&&list==null;i++){Thread.Sleep(300);list=SongList(root);}
   if(list==null)return 4;
   int total=Count(list);
   object o;list.TryGetCurrentPattern(ScrollPattern.Pattern,out o);
   var sp=(ScrollPattern)o;
   bool can=sp.Current.VerticallyScrollable;
   var keys=new List<string>();
   string was="";double at=0;
   for(int guard=0;guard<2000;guard++){
     var rows=can?RowsAt(list,sp,at,was):Rows(list);
     was=Signature(rows);
     var ids=rows.Select(RowId).ToArray();
     // where this piece goes on from what is there: after the longest end of the list found in it
     int from=0;
     if(keys.Count>0)for(int i=ids.Length-1;i>=0;i--){
       int n=0;while(n<=i&&n<keys.Count&&n<4&&ids[i-n]==keys[keys.Count-1-n])n++;
       if(n==Math.Min(4,Math.Min(i+1,keys.Count))&&n>0){from=i+1;break;}
     }
     var batch=new List<object>();
     for(int i=from;i<rows.Length;i++){
       string title,artist,time;
       if(!Fields(Group(rows[i]),out title,out artist,out time))continue;
       keys.Add(ids[i]);
       batch.Add(new{name=title.Length>300?title.Substring(0,300):title,sub=artist,time=time,album=Album(Group(rows[i])),fav=Liked(Group(rows[i])),added=Added(Group(rows[i])),uri=ids[i],at=Math.Round(at,3)});
     }
     bool end=!can||at>=99.999;
     Print(new{total=total,end=end,rows=batch});Console.Out.Flush();
     if(end)break;
     // two thirds of what one look holds, so the pieces always overlap
     double seen=total>0?100.0*rows.Length/total:sp.Current.VerticalViewSize*2;
     at=Math.Min(100,at+Math.Max(seen*0.6,0.2));
   }
   return keys.Count==0?4:0;
 }
 static int Length(A root){
   int last=-1;
   for(int i=0;i<16;i++){ // the same twice: the page has loaded
     var list=SongList(root);
     int n=list==null?0:Count(list);
     if(n>0&&n==last){Print(new{total=n});return 0;}
     last=n;Thread.Sleep(250);
   }
   return 4;
 }
 static int PlayAt(A root,Process p,string id,double at,string mark=null){
   var list=SongList(root);
   for(int i=0;i<14&&list==null;i++){Thread.Sleep(300);list=SongList(root);}
   if(list==null)return 4;
   object o;list.TryGetCurrentPattern(ScrollPattern.Pattern,out o);
   var sp=(ScrollPattern)o;
   foreach(double d in new[]{double.NaN,0.0,-1.0,1.0,-3.0,3.0}){ // first as it is, then where the row was read, then around it
     var rows=Double.IsNaN(d)||!sp.Current.VerticallyScrollable?Rows(list):RowsAt(list,sp,at+d,"");
     var row=rows.FirstOrDefault(x=>RowId(x)==id);
     if(row==null)continue;
     string title,artist,time;
     Fields(Group(row),out title,out artist,out time);
     return mark!=null?Mark(root,MoreButton(row),mark):PlayRow(root,row,p,title);
   }
   return 6;
 }
 static string[] Texts(A g){
   return g.CachedChildren.Cast<A>().Where(x=>x.Cached.ClassName=="TextBlock").Select(x=>Clean(x.Cached.Name)).Where(x=>x.Any(ch=>!Char.IsSurrogate(ch)&&Char.GetUnicodeCategory(ch)!=System.Globalization.UnicodeCategory.PrivateUse)).ToArray();
 }
 static A[] Found(A root,string id){
   using(Cache().Activate())return root.FindAll(TreeScope.Descendants,new PropertyCondition(A.AutomationIdProperty,id)).Cast<A>().ToArray();
 }
 static bool SameArtist(string a,string b){
   string x=Plain(a),y=Plain(b);
   return x!=""&&y!=""&&(x==y||x.Contains(y)||y.Contains(x)||
     Plain(Regex.Split(a,@"\s*(?:,|&)\s*")[0])==Plain(Regex.Split(b,@"\s*(?:,|&)\s*")[0]));
 }
 // Search inside Apple Music, then play the song from the Songs shelf of the results page.
 static int Catalog(A root,Process p,string title,string artist,string mark=null){
   if(String.IsNullOrWhiteSpace(title)||String.IsNullOrWhiteSpace(artist)||title.Length+artist.Length>500)return 9;
   string query=Clean(title+" "+artist);
   object o;
   Func<A> find=()=>root.FindFirst(TreeScope.Descendants,Class("AutoSuggestBox"));
   var box=find();
   if(box==null)return 11;
   var edit=box.FindFirst(TreeScope.Descendants,new PropertyCondition(A.AutomationIdProperty,"TextBox"));
   if(edit==null||!edit.TryGetCurrentPattern(ValuePattern.Pattern,out o))return 11;
   ((ValuePattern)o).SetValue(query);
   Thread.Sleep(250);
   box=find(); // typing opens the search page, which can rebuild the box
   if(box==null||!box.TryGetCurrentPattern(InvokePattern.Pattern,out o))return 11;
   ((InvokePattern)o).Invoke();
   var end=DateTime.UtcNow.AddSeconds(9);
   while(DateTime.UtcNow<end){
     Thread.Sleep(350);
     try{
       foreach(A g in Found(root,"TrackLockupShelfContent")){
         var f=Texts(g);
         if(f.Length<2||Plain(f[0])!=Plain(title)||!SameArtist(f[f.Length-1],artist))continue;
         return mark!=null?Mark(root,MoreButton(Parent(g)),mark):PlayRow(root,Parent(g),p,f[0]);
       }
     }catch(ElementNotAvailableException){} // the page is still being replaced
   }
    return 9;
  }
  // ---- Library and favorites, through the song's own menu. `what`: add, remove, favorite or unfavorite. Each names the state
  // it wants, so doing it twice changes nothing. Prints what the song is afterwards.
  static A MoreButton(A row){
    return row.FindAll(TreeScope.Descendants,TypeIs(ControlType.Button)).Cast<A>()
      .FirstOrDefault(x=>x.Current.AutomationId=="MoreButton"||x.Current.Name=="More");
  }
  static int Mark(A root,A button,string what){
    object o;
    if(!CancelQuestion(root))return 10;
    if(button==null||!button.TryGetCurrentPattern(InvokePattern.Pattern,out o))return 10;
    ((InvokePattern)o).Invoke();
    A add=null,remove=null,favorite=null;
    for(int i=0;i<25&&favorite==null;i++){
      Thread.Sleep(80);
      foreach(A item in root.FindAll(TreeScope.Descendants,TypeIs(ControlType.MenuItem))){
        string name,cls;
        try{name=Clean(item.Current.Name);cls=item.Current.ClassName;}catch(ElementNotAvailableException){continue;}
        if(cls=="MenuFlyoutItem"&&name=="Add to Library")add=item;
        if(cls=="MenuFlyoutItem"&&name=="Delete from Library")remove=item;
        if(cls=="ToggleMenuFlyoutItem"&&(name=="Favorite"||name=="Favorited"))favorite=item;
      }
    }
    if(favorite==null||!favorite.TryGetCurrentPattern(TogglePattern.Pattern,out o))return 10;
    var toggle=(TogglePattern)o;
    bool library=remove!=null,liked=toggle.Current.ToggleState==ToggleState.On;
    if(what=="favorite"||what=="unfavorite"){
      if(liked!=(what=="favorite")){toggle.Toggle();liked=!liked;}
    }else if(what=="add"&&!library){
      if(add==null||!add.TryGetCurrentPattern(InvokePattern.Pattern,out o))return 10;
      ((InvokePattern)o).Invoke();library=true;
    }else if(what=="remove"&&library){
      if(!remove.TryGetCurrentPattern(InvokePattern.Pattern,out o))return 10;
      ((InvokePattern)o).Invoke();
      if(!ConfirmDelete(root))return 13;
      library=false;
    }
    Print(new{library=library,favorite=liked});
    return 0;
  }
  // Apple Music asks "Are you sure you want to delete this item from your library?" in a dialog of its own.
  static A Question(A root){
    return root.FindAll(TreeScope.Descendants,new PropertyCondition(A.AutomationIdProperty,"PrimaryButton")).Cast<A>()
      .FirstOrDefault(x=>Clean(x.Current.Name)=="Delete from Library");
  }
  // One left open from before is about another song: closed without deleting anything.
  static bool CancelQuestion(A root){
    object o;
    for(int i=0;i<10;i++){
      if(Question(root)==null)return true;
      var no=root.FindFirst(TreeScope.Descendants,new PropertyCondition(A.AutomationIdProperty,"CloseButton"));
      if(no==null||!no.TryGetCurrentPattern(InvokePattern.Pattern,out o))return false;
      ((InvokePattern)o).Invoke();Thread.Sleep(300);
    }
    return false;
  }
  static bool ConfirmDelete(A root){
    object o;
    for(int i=0;i<20;i++){
      Thread.Sleep(120);
      var yes=Question(root);
      if(yes==null||!yes.Current.IsEnabled||!yes.TryGetCurrentPattern(InvokePattern.Pattern,out o))continue;
      ((InvokePattern)o).Invoke();
      for(int k=0;k<20;k++){Thread.Sleep(100);if(Question(root)==null)return true;}
      return false;
    }
    return true; // it did not ask
  }
  // The song in the player. It can have changed since the app showed it: then nothing is touched.
  static int MarkNow(A root,string what,string title){
    var lcd=root.FindFirst(TreeScope.Descendants,new PropertyCondition(A.AutomationIdProperty,"LCD"));
    if(lcd==null)using(Cache().Activate())lcd=root.FindFirst(TreeScope.Descendants,new PropertyCondition(A.AutomationIdProperty,"LCD"));
    var button=root.FindFirst(TreeScope.Descendants,new PropertyCondition(A.AutomationIdProperty,"ActionButton"));
    if(lcd==null||button==null)return 10;
    if(!Plain(lcd.Current.Name).StartsWith(Plain(title)))return 14;
    return Mark(root,button,what);
  }
  static int ClickStationFlyout(A root){
    object o;
    for(int i=0;i<25;i++){
      Thread.Sleep(80);
      foreach(A item in root.FindAll(TreeScope.Descendants,Class("MenuFlyoutItem"))){
        string name;
        try{name=Clean(item.Current.Name);}catch(ElementNotAvailableException){continue;}
        if(name.IndexOf("Create Station",StringComparison.OrdinalIgnoreCase)<0
          && name.IndexOf("Start Station",StringComparison.OrdinalIgnoreCase)<0
          && name.IndexOf("Station",StringComparison.OrdinalIgnoreCase)<0)continue;
        if(name.IndexOf("Share",StringComparison.OrdinalIgnoreCase)>=0)continue;
        if(!item.TryGetCurrentPattern(InvokePattern.Pattern,out o))return 10;
        ((InvokePattern)o).Invoke();
        return 0;
      }
    }
    return 10;
  }
  static int StationRow(A root,A row,Process music){
    if(row.Current.ProcessId!=music.Id)return 6;
    object o;
    var more=row.FindAll(TreeScope.Descendants,TypeIs(ControlType.Button)).Cast<A>()
      .FirstOrDefault(x=>x.Current.AutomationId=="MoreButton"||x.Current.Name=="More");
    if(more==null||!more.TryGetCurrentPattern(InvokePattern.Pattern,out o))return 10;
    ((InvokePattern)o).Invoke();
    return ClickStationFlyout(root);
  }
  static int StationAt(A root,Process p,string id,double at){
    var list=SongList(root);
    for(int i=0;i<14&&list==null;i++){Thread.Sleep(300);list=SongList(root);}
    if(list==null)return 4;
    object o;list.TryGetCurrentPattern(ScrollPattern.Pattern,out o);
    var sp=(ScrollPattern)o;
    foreach(double d in new[]{double.NaN,0.0,-1.0,1.0,-3.0,3.0}){
      var rows=Double.IsNaN(d)||!sp.Current.VerticallyScrollable?Rows(list):RowsAt(list,sp,at+d,"");
      var row=rows.FirstOrDefault(x=>RowId(x)==id);
      if(row==null)continue;
      return StationRow(root,row,p);
    }
    return 6;
  }
  static int CreateStation(A root,Process p,string title,string artist){
    // First try the Now Playing top bar's More (...) button if present
    object o;
    try{
      A topMore=null;
      using(Cache().Activate()){
        topMore=root.FindAll(TreeScope.Descendants,TypeIs(ControlType.Button)).Cast<A>()
          .Where(x=>{
            string n=Clean(x.Cached.Name), aid=x.Cached.AutomationId??"";
            var r=x.Cached.BoundingRectangle;
            return !r.IsEmpty && r.Top<220 && (aid=="MoreButton"||aid.IndexOf("More",StringComparison.OrdinalIgnoreCase)>=0||n=="More"||n.IndexOf("More",StringComparison.OrdinalIgnoreCase)>=0);
          })
          .OrderBy(x=>x.Cached.BoundingRectangle.Top)
          .FirstOrDefault();
      }
      if(topMore!=null&&topMore.TryGetCurrentPattern(InvokePattern.Pattern,out o)){
        ((InvokePattern)o).Invoke();
        if(ClickStationFlyout(root)==0)return 0;
      }
    }catch{}
    // Fallback: search for the song in Apple Music and click Create Station on its row
    if(String.IsNullOrWhiteSpace(title)||title.Length+artist.Length>500)return 9;
    string query=Clean(title+" "+artist);
    Func<A> find=()=>root.FindFirst(TreeScope.Descendants,Class("AutoSuggestBox"));
    var box=find();
    if(box==null)return 11;
    var edit=box.FindFirst(TreeScope.Descendants,new PropertyCondition(A.AutomationIdProperty,"TextBox"));
    if(edit==null||!edit.TryGetCurrentPattern(ValuePattern.Pattern,out o))return 11;
    ((ValuePattern)o).SetValue(query);
    Thread.Sleep(250);
    box=find();
    if(box==null||!box.TryGetCurrentPattern(InvokePattern.Pattern,out o))return 11;
    ((InvokePattern)o).Invoke();
    var end=DateTime.UtcNow.AddSeconds(9);
    while(DateTime.UtcNow<end){
      Thread.Sleep(350);
      try{
        foreach(A g in Found(root,"TrackLockupShelfContent")){
          var f=Texts(g);
          if(f.Length<2||Plain(f[0])!=Plain(title))continue;
          if(!String.IsNullOrWhiteSpace(artist)&&!SameArtist(f[f.Length-1],artist))continue;
          return StationRow(root,Parent(g),p);
        }
      }catch(ElementNotAvailableException){}
    }
    return 9;
  }
  static int ToggleShuffle(A root,Process p){
    A btn=null;
    using(Cache().Activate()){
      var all=root.FindAll(TreeScope.Descendants,new OrCondition(TypeIs(ControlType.Button),TypeIs(ControlType.CheckBox))).Cast<A>()
        .Where(x=>{
          string n=Clean(x.Cached.Name), aid=x.Cached.AutomationId??"";
          return aid.IndexOf("Shuffle",StringComparison.OrdinalIgnoreCase)>=0
              || n.Equals("Shuffle",StringComparison.OrdinalIgnoreCase)
              || n.StartsWith("Shuffle",StringComparison.OrdinalIgnoreCase);
        }).ToArray();
      btn=all.FirstOrDefault(x=>(x.Cached.AutomationId??"").IndexOf("Shuffle",StringComparison.OrdinalIgnoreCase)>=0 && x.GetSupportedPatterns().Contains(TogglePattern.Pattern))
        ?? all.FirstOrDefault(x=>x.GetSupportedPatterns().Contains(TogglePattern.Pattern))
        ?? all.OrderBy(x=>x.Cached.BoundingRectangle.Top).FirstOrDefault();
    }
    if(btn==null||btn.Current.ProcessId!=p.Id)return 10;
    object o;
    if(btn.TryGetCurrentPattern(TogglePattern.Pattern,out o)){
      var tp=(TogglePattern)o;
      tp.Toggle();
      Thread.Sleep(120);
      bool on=tp.Current.ToggleState==ToggleState.On;
      Print(new{shuffle=on});
      return 0;
    }
    if(btn.TryGetCurrentPattern(InvokePattern.Pattern,out o)){
      ((InvokePattern)o).Invoke();
      Thread.Sleep(120);
      string n=Clean(btn.Current.Name);
      bool on=n.IndexOf("On",StringComparison.OrdinalIgnoreCase)>=0;
      Print(new{shuffle=on});
      return 0;
    }
    return 10;
  }
  static int CycleRepeat(A root,Process p){
    A btn=null;
    using(Cache().Activate()){
      var all=root.FindAll(TreeScope.Descendants,new OrCondition(TypeIs(ControlType.Button),TypeIs(ControlType.CheckBox))).Cast<A>()
        .Where(x=>{
          string n=Clean(x.Cached.Name), aid=x.Cached.AutomationId??"";
          return aid.IndexOf("Repeat",StringComparison.OrdinalIgnoreCase)>=0
              || n.Equals("Repeat",StringComparison.OrdinalIgnoreCase)
              || n.StartsWith("Repeat",StringComparison.OrdinalIgnoreCase);
        }).ToArray();
      btn=all.FirstOrDefault(x=>(x.Cached.AutomationId??"").IndexOf("Repeat",StringComparison.OrdinalIgnoreCase)>=0)
        ?? all.OrderBy(x=>x.Cached.BoundingRectangle.Top).FirstOrDefault();
    }
    if(btn==null||btn.Current.ProcessId!=p.Id)return 10;
    object o;
    if(btn.TryGetCurrentPattern(InvokePattern.Pattern,out o)){
      ((InvokePattern)o).Invoke();
    }else if(btn.TryGetCurrentPattern(TogglePattern.Pattern,out o)){
      ((TogglePattern)o).Toggle();
    }else return 10;
    Thread.Sleep(120);
    string name=Clean(btn.Current.Name);
    int mode=-1;
    if(name.IndexOf("One",StringComparison.OrdinalIgnoreCase)>=0||name.IndexOf("Song",StringComparison.OrdinalIgnoreCase)>=0||name.IndexOf("1",StringComparison.OrdinalIgnoreCase)>=0)mode=1;
    else if(name.IndexOf("All",StringComparison.OrdinalIgnoreCase)>=0)mode=2;
    else if(name.IndexOf("Off",StringComparison.OrdinalIgnoreCase)>=0||name.IndexOf("None",StringComparison.OrdinalIgnoreCase)>=0)mode=0;
    else if(btn.TryGetCurrentPattern(TogglePattern.Pattern,out o)){
      var st=((TogglePattern)o).Current.ToggleState;
      mode=st==ToggleState.On?2:(st==ToggleState.Indeterminate?1:0);
    }
    Print(new{repeat=mode});
    return 0;
  }
  static int Main(string[] args){
    Console.OutputEncoding=new UTF8Encoding(false);
    var timeout=new Thread(()=>{Thread.Sleep(args.Length>0&&args[0]=="all"?120000:20000);GiveBack();Unveil();Environment.Exit(8);});
    timeout.IsBackground=true;timeout.Start();
    try{
      var p=Process.GetProcessesByName("AppleMusic").FirstOrDefault(x=>x.MainWindowHandle!=IntPtr.Zero);
      if(p==null)return 2;
      var root=A.FromHandle(p.MainWindowHandle);
      if(root.Current.ProcessId!=p.Id)return 3;
      before=GetForegroundWindow();musicPid=(uint)p.Id;
      if(Owner(before)==musicPid)before=IntPtr.Zero;
      if(args.Length==0||(args[0]!="all"&&args[0]!="count"))Veil();
      if(IsIconic(p.MainWindowHandle)){ // a minimized window has no rows to read: shown again behind everything else
        ShowWindow(p.MainWindowHandle,4);
        SetWindowPos(p.MainWindowHandle,new IntPtr(1),0,0,0,0,0x13);
        Thread.Sleep(600);
      }
      string mode=args.Length>0?args[0]:"--check", id=args.Length>1?args[1]:"";
      bool whole=(mode=="all"||mode=="count")&&args.Length>=3,count=whole&&mode=="count";
      string row="";double percent=0;bool rowStation=false;string rowTitle="",rowArtist="";
      if((args.Length==7&&(mode=="playat"||mode=="stationat"))||(args.Length==8&&mode=="markat")){
        rowTitle=args[args.Length-2];rowArtist=args[args.Length-1];
        args=args.Take(args.Length-2).ToArray();
      }
      // mark <what> now <title> | mark <what> song <artist> <title> | markat <what> <row> <library|playlist|current> <playlist id> <percent>
      string mark=(mode=="mark"||mode=="markat")&&args.Length>=4?args[1]:null;
      if(mark!=null&&!new[]{"add","remove","favorite","unfavorite"}.Contains(mark))return 5;
      if(mode=="mark"&&args.Length==4&&args[2]=="now")return MarkNow(root,mark,args[3]);
      if(mode=="mark"&&args.Length==5&&args[2]=="song")return Catalog(root,p,args[4],args[3],mark);
      if(mode=="markat"&&args.Length==6)args=new[]{"playat",args[2],args[3],args[4],args[5]};
      mode=args.Length>0?args[0]:mode;
      if(whole){mode=args[1];id=args[2];}
      else if((mode=="playat"||mode=="stationat")&&args.Length==5){
        rowStation=mode=="stationat";
        row=args[1];mode=args[2];id=args[3];
        Double.TryParse(args[4],System.Globalization.NumberStyles.Float,System.Globalization.CultureInfo.InvariantCulture,out percent);
      }
      if(mode=="shuffle")return ToggleShuffle(root,p);
      if(mode=="repeat")return CycleRepeat(root,p);
      if(mode=="station"&&args.Length==3)return CreateStation(root,p,args[2],id);
      if(mode=="open"&&args.Length==3)return Catalog(root,p,args[2],id);
      if(mode=="playlists"||mode=="playlist"||mode=="library"||mode=="--check"){
       if(mode=="playlists"||mode=="playlist"){ // a closed Playlists header has no entries
         object ex;
         var head=root.FindFirst(TreeScope.Descendants,new PropertyCondition(A.AutomationIdProperty,"Sidebar_Header_Playlists"));
         if(head!=null&&head.TryGetCurrentPattern(ExpandCollapsePattern.Pattern,out ex)&&((ExpandCollapsePattern)ex).Current.ExpandCollapseState==ExpandCollapseState.Collapsed){
           ((ExpandCollapsePattern)ex).Expand();Thread.Sleep(700);
         }
       }
       var nav=Nav(root);
       var songs=nav.FirstOrDefault(x=>x.Cached.Name=="Songs");
       var playlists=nav.SkipWhile(x=>x.Cached.Name!="All Playlists").Skip(1)
          .Where(x=>!String.IsNullOrWhiteSpace(x.Cached.Name)).Take(150).ToArray();
       if(mode=="--check")Console.WriteLine("Songs tab={0}, playlist entries={1}",songs!=null,playlists.Length);
       if(mode=="playlists"){
         Print(playlists.Select(x=>new{name=Clean(x.Cached.Name),sub="Apple Music",uri=Id(x.Cached.Name)}));return 0;
       }
       if(mode=="library"||mode=="playlist"){
         var target=mode=="library"?songs:playlists.SingleOrDefault(x=>Id(x.Cached.Name)==id);
         if(target==null)return 6;
         object selection;
         if(!target.TryGetCurrentPattern(SelectionItemPattern.Pattern,out selection)||!((SelectionItemPattern)selection).Current.IsSelected){
           if(!Activate(target,false))return 6;
           Thread.Sleep(850);
         }
       }
     }
     if(count)return Length(root);
     if(whole)return All(root);
     if(row!=""){
      int code=rowStation?StationAt(root,p,row,percent):PlayAt(root,p,row,percent,mark);
      if(code!=6||rowTitle=="")return code;
      return rowStation?CreateStation(root,p,rowTitle,rowArtist):Catalog(root,p,rowTitle,rowArtist,mark);
    }
     A[] groups=Groups(root);
     for(int i=0;i<14&&groups.Length==0&&(mode=="library"||mode=="playlist");i++){Thread.Sleep(300);groups=Groups(root);} // the page is still loading
     if(groups.Length==0)return 4;
     if(mode=="forward"||mode=="backward"){
       var list=Parent(Parent(groups[0]));
       object pattern;
       if(!list.TryGetCurrentPattern(ScrollPattern.Pattern,out pattern))return 6;
       var scroll=(ScrollPattern)pattern;
       if(!scroll.Current.VerticallyScrollable)return 7;
       double at=scroll.Current.VerticalScrollPercent;
       if((mode=="forward" && at>=99.999)||(mode=="backward" && at<=0))return 7;
       scroll.Scroll(ScrollAmount.NoAmount,mode=="forward"?ScrollAmount.LargeIncrement:ScrollAmount.LargeDecrement);
       Thread.Sleep(350);groups=Groups(root);
     }
     if(groups.Length==0)return 4;
     var bounds=Parent(Parent(groups[0])).Current.BoundingRectangle;
     var page=groups.Where(g=>!g.Cached.BoundingRectangle.IsEmpty && bounds.IntersectsWith(g.Cached.BoundingRectangle)).ToArray();
     if(page.Length==0)page=groups;
     var result=new List<object>();
     int named=0; A match=null; string wanted="";
     foreach(var g in page){
       string title,artist,time;
       if(!Fields(g,out title,out artist,out time))continue;
       if(title==""||title.Length>500)continue;
       if(artist!="")named++;
       string key=Id(g.Cached.Name);
       if(mode=="play"&&key==id&&match==null){
         match=Parent(g);wanted=title;
       }
       result.Add(new{name=title,sub=artist+"   "+time,uri=key});
     }
     if(mode=="--check"){
       Console.WriteLine("Groups={0}, songs={1}, artist fields={2}",groups.Length,result.Count,named);
       if(result.Count>0)Console.WriteLine("Row invoke supported={0}, identity matches={1}",Parent(page[0]).GetSupportedPatterns().Contains(InvokePattern.Pattern),Id(Parent(page[0]).Current.Name)==Id(page[0].Cached.Name));
     }else if(mode=="play"){
       if(match==null||match.Current.ClassName!="ListViewItem"||match.Current.ProcessId!=p.Id||Id(match.Current.Name)!=id)return 6;
       return PlayRow(root,match,p,wanted);
     }else Print(result);
     return result.Count==0?4:0;
   }catch(Exception e){Console.Error.WriteLine(e.GetType().Name);return 5;}
   finally{GiveBack();Unveil();}
 }
}

