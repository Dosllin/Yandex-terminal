using System;
using System.IO;
using System.Linq;
using System.Windows.Forms;
using System.Web.Script.Serialization;

class RemovalTests {
    sealed class Sample:EchoPaths {
        internal string current;
        internal Sample(string sandbox) {
            Menu=Directory.CreateDirectory(Path.Combine(sandbox,"Menu")).FullName;
            Desktop=Directory.CreateDirectory(Path.Combine(sandbox,"Desktop")).FullName;
            Terminal=Directory.CreateDirectory(Path.Combine(sandbox,"Terminal")).FullName;
            Data=Directory.CreateDirectory(Path.Combine(sandbox,"Data")).FullName;
        }
        internal override string Registered(){return current;}
        internal override void Unregister(string root){if(Removal.Same(current,root))current=null;}
    }
    static void Check(bool ok,string s){if(!ok)throw new Exception(s);}
    [STAThread] static int Main(string[] args) {
        try {
            string input=Path.GetFullPath(args[0]);
            string sandbox=Directory.CreateDirectory(Path.Combine(Environment.CurrentDirectory,"case-"+Guid.NewGuid().ToString("N").Substring(0,12))).FullName;
            var shell=new Sample(sandbox);
            var app=new Removal(shell);
            var root=Directory.CreateDirectory(Path.Combine(sandbox,"Плеер ECHO")).FullName;
            shell.current=root;
            foreach(string item in Directory.EnumerateFiles(input,"*",SearchOption.AllDirectories)){
                var dest=Path.Combine(root,item.Substring(input.Length+1));
                Directory.CreateDirectory(Path.GetDirectoryName(dest));File.Copy(item,dest);
            }
            File.WriteAllText(root+@"\echo.managed",Removal.MarkerValue);
            File.WriteAllText(root+@"\song.flac","keep");
            File.WriteAllText(root+@"\README.md","edited");
            string track=root+@"\ECHO.exe";
            string portable=Directory.CreateDirectory(sandbox+@"\portable").FullName;
            File.Copy(track,portable+@"\ECHO.exe");
            var prof=shell.Terminal+@"\ECHO.json";
            File.WriteAllText(prof,new JavaScriptSerializer().Serialize(new {profiles=new[]{new {commandline="\""+track+"\"",startingDirectory=root}}}));
            File.WriteAllText(shell.Terminal+@"\ECHO-Connect.json","{}");
            var shortcut=shell.Menu+@"\"+EchoPaths.Unlink+".lnk";
            dynamic wsh=Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
            dynamic link=wsh.CreateShortcut(shortcut);
            link.TargetPath=root+@"\Uninstall.exe";link.WorkingDirectory=root;link.Save();
            string other=shell.Desktop+@"\ECHO — Яндекс Музыка.lnk";
            dynamic alt=wsh.CreateShortcut(other);
            alt.TargetPath=portable+@"\ECHO.exe";alt.WorkingDirectory=portable;alt.Save();
            foreach(string f in new[]{"history.json","yandex-session","settings.json","library_cache.json"})File.WriteAllText(shell.Data+"\\"+f,"keep");
            string cache=Directory.CreateDirectory(shell.Data+@"\lyrics_cache").FullName;
            File.WriteAllText(cache+@"\12345678abcdef00.json","cache");
            File.WriteAllText(cache+@"\my.json","keep");
            using(var ui=new UninstallWindow(app)){
                Check(!ui.Controls.OfType<CheckBox>().Single().Checked&&ui.CancelButton!=null,"Defaults");
            }
            bool blocked=false;
            try{app.Run(shell.Data,false,(i,s)=>{});}catch(IOException){blocked=true;}
            Check(blocked,"Unknown folder");
            int prev=0;
            app.Run(root,false,(i,s)=>{Check(i>=prev,"progress");prev=i;});
            Check(prev==100&&shell.current==null,"completion");
            Check(!File.Exists(prof)&&!File.Exists(shortcut)&&File.Exists(other)&&File.Exists(shell.Terminal+@"\ECHO-Connect.json"),"shell");
            var left=Directory.GetFiles(root,"*",SearchOption.AllDirectories);
            Check(left.Length==2&&File.Exists(root+@"\song.flac")&&File.ReadAllText(root+@"\README.md")=="edited","leftovers: "+String.Join(",",left.Take(6)));
            Check(File.Exists(shell.Data+@"\library_cache.json")&&File.Exists(cache+@"\12345678abcdef00.json"),"default cache");
            shell.current=root;
            app.Run(portable,true,(i,s)=>{});
            Check(!Directory.Exists(portable)&&shell.current==root,"portable");
            Check(!File.Exists(shell.Data+@"\library_cache.json")&&!File.Exists(cache+@"\12345678abcdef00.json")&&File.Exists(cache+@"\my.json"),"cleanup");
            foreach(string f in new[]{"history.json","yandex-session","settings.json"})Check(File.ReadAllText(shell.Data+"\\"+f)=="keep",f);
            Console.WriteLine("OK: managed, portable, invalid folder, UI, shell, progress, cache, data preservation");
            return 0;
        }catch(Exception e){Console.Error.WriteLine(e);return 1;}
    }
}
