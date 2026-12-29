using System;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Text;
using System.Reflection;
using System.Drawing;
using System.Windows.Forms;
using System.Web.Script.Serialization;
using Microsoft.Win32;

[assembly: AssemblyTitle("ECHO Setup")]
[assembly: AssemblyProduct("ECHO")]
[assembly: AssemblyVersion("4.0.0.0")]
[assembly: AssemblyFileVersion("4.0.0.4")]
[assembly: System.Runtime.Versioning.TargetFramework(".NETFramework,Version=v4.5")]

partial class ECHOSetup : Form {
    static readonly string Local=Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
    static string Root=InstalledFolder();
    static string InstalledFolder() {
        try {
            using (var reg=Registry.CurrentUser.OpenSubKey(Key)) {
                var path=reg==null?null:reg.GetValue("InstallLocation") as string;
                if(!String.IsNullOrEmpty(path) && Path.IsPathRooted(path) && File.Exists(Path.Combine(path,"echo.managed")))
                    return Path.GetFullPath(path);
            }
        } catch(System.Security.SecurityException) {
            // Sandboxed extraction tests do not require registry access.
        } catch(UnauthorizedAccessException) {}
        return Path.Combine(Local,"Programs","ECHOTerminal");
    }
    static readonly string StartFolder=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs),"ECHO");
    static readonly string Desktop=Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
    static readonly string Fragments=Path.Combine(Local,"Microsoft","Windows Terminal","Fragments","ECHOTerminal");
    static string Marker { get {return Path.Combine(Root,"echo.managed");} }
    const string Key=@"Software\Microsoft\Windows\CurrentVersion\Uninstall\ECHOTerminal";
    const string Id="ECHOTerminal/3";
    const string Y="ECHO", Legacy="ECHO-Connect";
    // Framework 4.x provides the char[] overloads. A newer compiler may
    // otherwise bind Split, Trim and TrimEnd to incompatible char overloads.
    static readonly char[] ZipSeparators = new char[] { '/' };

    static Stream Payload(){return Assembly.GetExecutingAssembly().GetManifestResourceStream("payload.zip");}
    static string Safe(string name){
        if(name.Contains(":")||name.Contains(@"\")||name.Split(ZipSeparators, StringSplitOptions.None).Any(p=>p==".."||p=="."||p==""))throw new InvalidDataException(name);
        string file=Path.GetFullPath(Path.Combine(Root,name));
        if(!file.StartsWith(Root+Path.DirectorySeparatorChar,StringComparison.OrdinalIgnoreCase))throw new InvalidDataException(name);
        return file;
    }
    static void CheckPath(string file) {
        for(string p=file;!String.IsNullOrEmpty(p) && p.Length>=Root.Length;p=Path.GetDirectoryName(p))
            if((Directory.Exists(p)||File.Exists(p)) && (File.GetAttributes(p)&FileAttributes.ReparsePoint)!=0)
                throw new IOException("Ссылка в папке установки: "+p);
    }
    static void Extract(string dest,Action<int,string> progress=null){
        using(var z=new ZipArchive(Payload(),ZipArchiveMode.Read)){
            long total=z.Entries.Sum(e=>e.Length);
            long done=0;
            int last=-1;
            foreach(var e in z.Entries){
                string file=Safe(e.FullName);
                CheckPath(file);
                if(dest!=Root)file=Path.Combine(dest,e.FullName);
                Directory.CreateDirectory(Path.GetDirectoryName(file));
                using(var output=File.Create(file))using(var input=e.Open())input.CopyTo(output);
                if(new FileInfo(file).Length!=e.Length)throw new IOException(e.FullName);
                done+=e.Length;
                int percent=(int)(done*92/Math.Max(1L,total));
                if(progress!=null && percent!=last) {
                    last=percent;
                    progress(percent,e.FullName.StartsWith("runtime/")?"Установка компонентов":"Копирование файлов ECHO");
                }
            }
        }
    }
    static void Link(string target,string folder,string label) {
        Directory.CreateDirectory(folder);
        string exe=Path.Combine(Root,target+".exe");
        dynamic shell=Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
        dynamic link=shell.CreateShortcut(Path.Combine(folder,label+".lnk"));
        string wt=Path.Combine(Local,"Microsoft","WindowsApps","wt.exe");
        bool terminal=target!="Uninstall"&&File.Exists(wt);
        link.TargetPath=terminal?wt:exe;
        link.Arguments=terminal?"-w new new-tab -d \""+Root+"\" \""+exe+"\"":"";
        link.WorkingDirectory=Root;
        link.IconLocation=Path.Combine(Root,"ECHO.ico")+",0";
        link.Save();
    }
    static void Shortcuts(string target,bool use,bool desktop,bool terminal) {
        string label=target==Y?"ECHO — Яндекс Музыка":"ECHO Connect";
        foreach(string dir in new[]{StartFolder,Desktop}) {
            if(String.IsNullOrEmpty(dir))continue;
            string file=Path.Combine(dir,label+".lnk");
            if(File.Exists(file)){dynamic sh=Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));dynamic old=sh.CreateShortcut(file);if(!String.Equals((string)old.WorkingDirectory,Root,StringComparison.OrdinalIgnoreCase))continue;}
            if(use&&(dir==StartFolder||desktop))Link(target,dir,label);
            else if(File.Exists(file)&&File.Exists(Marker))File.Delete(file);
        }
        string json=Path.Combine(Fragments,target+".json");
        if(File.Exists(json)&&File.ReadAllText(json).IndexOf(new JavaScriptSerializer().Serialize(Root).Trim(new char[] { '"' }),StringComparison.OrdinalIgnoreCase)<0)return;
        if(use&&terminal){
            Directory.CreateDirectory(Fragments);
            var p=new { name=label,commandline="\""+Path.Combine(Root,target+".exe")+"\"",icon=Path.Combine(Root,"ECHO.ico"),startingDirectory=Root,closeOnExit="graceful"};
            File.WriteAllText(json,new JavaScriptSerializer().Serialize(new {profiles=new[]{p}}),new UTF8Encoding(false));
        }else if(File.Exists(json)&&File.Exists(Marker))File.Delete(json);
    }
    static void CheckInstall(){
        CheckPath(Root);CheckPath(Marker);CheckPath(Path.Combine(Root,"Setup.exe"));CheckPath(Path.Combine(Root,"Uninstall.exe"));
        if(Directory.Exists(Root)&&Directory.EnumerateFileSystemEntries(Root).Any() &&
        (!File.Exists(Marker)||File.ReadAllText(Marker)!=Id))
        throw new IOException("Папка уже занята. Установка остановлена: "+Root);
        foreach(string f in new[]{Y,Legacy}) {
            foreach(var process in System.Diagnostics.Process.GetProcessesByName(f)) {
                using(process) {
                    string running;
                    try { running=process.MainModule.FileName; }
                    catch(InvalidOperationException) { continue; }
                    catch(System.ComponentModel.Win32Exception) { continue; }
                    if(String.Equals(running,Path.Combine(Root,f+".exe"),StringComparison.OrdinalIgnoreCase))
                        throw new IOException("Закрой "+f+" перед изменением установки.");
                }
            }
        }
    }
    // Remove only the companion shipped by previous managed installers.
    static void RetireCompanion() {
        if(!File.Exists(Marker) || File.ReadAllText(Marker)!=Id)return;
        var path = Safe(Legacy + ".exe");
        CheckPath(path);
        if(File.Exists(path)) {
            string hash;
            using(var sha=System.Security.Cryptography.SHA256.Create())
            using(var input=File.OpenRead(path))hash=Convert.ToBase64String(sha.ComputeHash(input));
            if(!new[]{
                "MThaSxSsAH9Gk53QOE5E94pIBPOpz6b+nFfYDJbZmT8=",
                "sOl2h1qff/+p5y2zHMb+RiWlmusTB8KLM/c/P4QuNQY=",
                "RzPgeEBYKgO9KvAB1yRhJ+QrPg4kbQbslrXZSaDEUyM=",
                "arAeJLdMlYNiCbRdjaFhs68+mZXYmXtSw63RFSQX4wA=",
                "4xX7rjJcR52s3gM3LJN7nVyY9hdNCcf0YYHwbbvDpdY="
            }.Contains(hash)) return;
            File.Delete(path);
        }
        Shortcuts(Legacy,false,false,false);
    }
    static void Install(bool desk,bool profile,Action<int,string> progress) {
            CheckInstall();
            bool upgrading=File.Exists(Marker);
            Directory.CreateDirectory(Root);
            File.WriteAllText(Marker,Id);
            Extract(Root,progress);
            progress(94,"Обновление компонентов");
            if(upgrading) RetireCompanion();
            string uninstall=Path.Combine(Root,"Uninstall.exe");
            progress(96,"Создание ярлыков");
            Shortcuts(Y,true,desk,profile);
            if(!String.IsNullOrEmpty(StartFolder))Link("Uninstall",StartFolder,EchoPaths.Unlink);
            progress(99,"Регистрация приложения");
            using(var reg=Registry.CurrentUser.CreateSubKey(Key)){
                reg.SetValue("DisplayName","ECHO");
                reg.SetValue("DisplayIcon",Path.Combine(Root,"ECHO.ico"));
                reg.SetValue("DisplayVersion","4.0.0");
                reg.SetValue("InstallLocation",Root);
                reg.SetValue("UninstallString","\""+uninstall+"\"");
                reg.SetValue("NoModify",1,RegistryValueKind.DWord);
                reg.SetValue("NoRepair",1,RegistryValueKind.DWord);
            }
            if(upgrading)new Removal(new EchoPaths()).RetireOldSetup(Root);
            progress(100,"Готово");
    }
    [STAThread] static int Main(string[] args){
        bool test=args.Length==2&&args[0]=="--test-extract";
        try{
            if(test){var dest=Path.GetFullPath(args[1]);if(Directory.Exists(dest))return 2;
              int previous=-1;
              Extract(dest,(n,t)=>{
                  if(n<previous || n>92 || String.IsNullOrEmpty(t))throw new InvalidDataException("Progress");
                  previous=n;
              });
              if(previous!=92)throw new InvalidDataException("Final progress");
              return 0;}
            Application.EnableVisualStyles();
            if(args.Length==1&&args[0]=="/uninstall"){Environment.CurrentDirectory=Path.GetTempPath();Application.Run(new UninstallWindow());}else Application.Run(new ECHOSetup());
            return 0;
        }catch(Exception e){if(!test)MessageBox.Show(e.Message,"ECHO");else Console.Error.WriteLine(e.Message);return 1;}
    }
}
