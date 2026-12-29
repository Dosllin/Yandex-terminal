using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;
using System.Windows.Forms;
using Microsoft.Win32;

#if REMOVER
[assembly: AssemblyTitle("Удаление ECHO")]
[assembly: AssemblyProduct("ECHO")]
[assembly: AssemblyVersion("4.0.0.0")]
[assembly: AssemblyFileVersion("4.0.0.4")]
[assembly: System.Runtime.Versioning.TargetFramework(".NETFramework,Version=v4.5")]
#endif

internal class EchoPaths {
    internal const string Registration=@"Software\Microsoft\Windows\CurrentVersion\Uninstall\ECHOTerminal";
    internal const string Unlink="Удалить ECHO";
    internal string Menu=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs),"ECHO");
    internal string Desktop=Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
    internal string Terminal=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"Microsoft","Windows Terminal","Fragments","ECHOTerminal");
    internal string Data=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"music-yandex");
    internal virtual string Registered(){
        using(var reg=Registry.CurrentUser.OpenSubKey(Registration))
            return reg==null?null:reg.GetValue("InstallLocation") as string;
    }
    internal virtual void Unregister(string root){
        if(Removal.Same(Registered(),root)) Registry.CurrentUser.DeleteSubKey(Registration,false);
    }
}

internal class Removal {
    internal const string MarkerValue="ECHOTerminal/3";
    readonly Dictionary<string,HashSet<string>> entries=new Dictionary<string,HashSet<string>>(StringComparer.OrdinalIgnoreCase);
    readonly EchoPaths paths;
    internal Removal(EchoPaths locations) {
        paths=locations;
        using(var rd=new StreamReader(Assembly.GetExecutingAssembly().GetManifestResourceStream("files.lst"),Encoding.UTF8)){
            string line;
            while((line=rd.ReadLine())!=null) {
                if(line.Length==0)continue;
                int at=line.IndexOf(' ');
                if(at!=44)throw new InvalidDataException("Список файлов ECHO повреждён.");
                string name=line.Substring(at+1);
                if(!entries.ContainsKey(name))entries[name]=new HashSet<string>();
                entries[name].Add(line.Substring(0,at));
            }
        }
    }
    internal static string Hash(string path) {
        using(var alg=SHA256.Create())
        using(var input=File.OpenRead(path))return Convert.ToBase64String(alg.ComputeHash(input));
    }
    internal static bool Same(string a,string b) {
        if(String.IsNullOrEmpty(a)||String.IsNullOrEmpty(b)||!Path.IsPathRooted(a)||!Path.IsPathRooted(b))return false;
        return String.Equals(Path.GetFullPath(a).TrimEnd(new[]{'\\'}),Path.GetFullPath(b).TrimEnd(new[]{'\\'}),StringComparison.OrdinalIgnoreCase);
    }
    internal static string Guard(string root,string relative) {
        if(relative.IndexOfAny(new[]{':','\\'})>=0||relative.Split(new[]{'/'}).Any(p=>p==""||p=="."||p==".."))throw new InvalidDataException(relative);
        string current=root;
        foreach(string part in new[]{""}.Concat(relative.Split(new[]{'/'}))) {
            if(part.Length>0) current=Path.Combine(current,part);
            try {
                if((File.GetAttributes(current)&FileAttributes.ReparsePoint)!=0)
                    throw new IOException("Ссылка в пути. Удаление остановлено: "+current);
            } catch(FileNotFoundException){} catch(DirectoryNotFoundException){}
        }
        return current;
    }
    internal bool IsRelease(string file,string relative) {
        HashSet<string> allowed;
        return entries.TryGetValue(relative,out allowed)&&File.Exists(file)&&allowed.Contains(Hash(file));
    }
    internal void RetireOldSetup(string dir) {
        string old=Guard(dir,"Setup.exe");
        if(IsRelease(old,"Setup.exe")&&!Same(old,Application.ExecutablePath))File.Delete(old);
    }
    internal string InitialPath() {
        string own=Path.GetDirectoryName(Application.ExecutablePath);
        if(File.Exists(Path.Combine(own,"ECHO.exe")))return own;
        string reg=paths.Registered();
        if(!String.IsNullOrEmpty(reg)&&Directory.Exists(reg))return reg;
        string fallback=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"Programs","ECHOTerminal");
        return File.Exists(Path.Combine(fallback,"echo.managed"))?fallback:"";
    }
    internal static void Empty(string folder) {
        if(String.IsNullOrEmpty(folder)||!Directory.Exists(folder))return;
        if((File.GetAttributes(folder)&FileAttributes.ReparsePoint)==0&&!Directory.EnumerateFileSystemEntries(folder).Any())Directory.Delete(folder,false);
    }
    static void CheckIdle(string root,bool caches) {
        foreach(string exe in new[]{"ECHO","ECHO-Connect"}) {
            foreach(var p in Process.GetProcessesByName(exe))using(p){
                try {
                    if(caches||Same(p.MainModule.FileName,Path.Combine(root,exe+".exe")))
                        throw new IOException("Сначала закрой "+exe+" через Q. Если окно в трее, открой его через значок ECHO.");
                }catch(InvalidOperationException){}catch(System.ComponentModel.Win32Exception){}
            }
        }
    }
    static bool OwnedLink(string path,string root,string exe) {
        dynamic shell=Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
        dynamic link=shell.CreateShortcut(path);
        string target=link.TargetPath, args=link.Arguments;
        string file=Path.Combine(root,exe);
        return Same((string)link.WorkingDirectory,root) &&
            (Same(target,file)||(String.Equals(Path.GetFileName(target),"wt.exe",StringComparison.OrdinalIgnoreCase)
                &&args!=null&&args.EndsWith("\""+file+"\"",StringComparison.OrdinalIgnoreCase)));
    }
    static bool OwnedProfile(string file,string root,string exe) {
        if(new FileInfo(file).Length>65536)return false;
        try {
            var json=new JavaScriptSerializer().DeserializeObject(File.ReadAllText(file)) as Dictionary<string,object>;
            object value;
            if(json==null||json.Count!=1||!json.TryGetValue("profiles",out value))return false;
            var list=value as object[];
            if(list==null||list.Length!=1)return false;
            var first=list[0] as Dictionary<string,object>;
            object dir,cmd;
            return first!=null&&first.TryGetValue("startingDirectory",out dir)&&first.TryGetValue("commandline",out cmd)
                && Same(dir as string,root)&&Same((cmd as string??"").Trim(new char[]{'"'}),Path.Combine(root,exe));
        }catch(ArgumentException){return false;}catch(InvalidOperationException){return false;}
    }
    void ShellFiles(string root,List<string> files) {
        foreach(string exe in new[]{"ECHO.exe","ECHO-Connect.exe","Uninstall.exe"}) {
            string label=exe=="ECHO.exe"?"ECHO — Яндекс Музыка":exe=="Uninstall.exe"?EchoPaths.Unlink:"ECHO Connect";
            foreach(string d in new[]{paths.Menu,paths.Desktop}){
                if(String.IsNullOrEmpty(d)||!Directory.Exists(d))continue;
                string file=Guard(d,label+".lnk");
                if(File.Exists(file)&&OwnedLink(file,root,exe))files.Add(file);
            }
            if(exe=="Uninstall.exe"||!Directory.Exists(paths.Terminal))continue;
            var fragment=Guard(paths.Terminal,Path.GetFileNameWithoutExtension(exe)+".json");
            if(File.Exists(fragment)&&OwnedProfile(fragment,root,exe))files.Add(fragment);
        }
    }
    void CacheFiles(List<string> files) {
        string index=Guard(paths.Data,"library_cache.json");
        if(File.Exists(index))files.Add(index);
        foreach(var d in new[]{"lyrics_cache","studio-catalog"}){
            string folder=Guard(paths.Data,d);
            if(!Directory.Exists(folder))continue;
            foreach(string file in Directory.EnumerateFiles(folder,"*.json")){
                string name=Path.GetFileName(file);
                if(Regex.IsMatch(name,d=="lyrics_cache"?@"^[a-f0-9]{16}\.json$":@"^[a-f0-9]{1,16}\.json$"))
                    files.Add(Guard(paths.Data,d+"/"+name));
            }
        }
    }
    internal string Validate(string dir,out bool managed) {
        if(String.IsNullOrWhiteSpace(dir)||!Path.IsPathRooted(dir))throw new IOException("Выбери папку ECHO.");
        string root=Path.GetFullPath(dir).TrimEnd(new char[]{'\\'});
        if(root.Length<=3||!Directory.Exists(root))throw new IOException("Папка ECHO не найдена.");
        var marker=Guard(root,"echo.managed");
        managed=File.Exists(marker)&&File.ReadAllText(marker)==MarkerValue;
        if(File.Exists(marker)&&!managed)throw new IOException("Неизвестный формат установки. Проверь выбранную папку.");
        string main=Guard(root,"ECHO.exe");
        if(!IsRelease(main,"ECHO.exe") && !(managed && Same(paths.Registered(),root)&&!File.Exists(main)))
            throw new IOException("Не найдена поддерживаемая копия ECHO 3.1 или 4.0. Выбери папку с ECHO.exe.");
        return root;
    }
    internal string Run(string dir,bool cache,Action<int,string> progress) {
        bool managed;
        var root=Validate(dir,out managed);
        CheckIdle(root,cache);
        var files=new List<string>();
        var folders=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        int i=0;
        foreach(var pair in entries) {
            if(++i%35==0)progress(i*43/entries.Count,"Проверка файлов ECHO");
            if(!managed&&pair.Key=="Setup.exe")continue;
            string file=Guard(root,pair.Key);
            if(!File.Exists(file))continue;
            if(!pair.Value.Contains(Hash(file)))continue;
            if(Same(file,Application.ExecutablePath))continue;
            if(pair.Key!="ECHO.exe")files.Add(file);
            for(string d=Path.GetDirectoryName(file);d.Length>root.Length;d=Path.GetDirectoryName(d))folders.Add(d);
        }
        if(managed)ShellFiles(root,files);
        if(cache)CacheFiles(files);
        var main=Guard(root,"ECHO.exe");
        if(File.Exists(main))files.Add(main);
        string uninstall=Guard(root,"Uninstall.exe");
        bool self=Same(uninstall,Application.ExecutablePath);
        if(File.Exists(uninstall)&&!self&&Hash(uninstall)==Hash(Application.ExecutablePath))files.Add(uninstall);
        foreach(var file in files){
            var info=new FileInfo(file);
            if(info.IsReadOnly)throw new IOException("Файл доступен только для чтения: "+file);
            using(var h=File.Open(file,FileMode.Open,FileAccess.Read,FileShare.None)){}
        }
        CheckIdle(root,cache);
        i=0;
        foreach(var file in files){
            if(++i%28==0)progress(45+i*48/files.Count,"Удаление файлов ECHO");
            File.Delete(file);
        }
        foreach(var d in folders.OrderByDescending(x=>x.Length))Empty(d);
        if(cache)foreach(var d in new[]{"lyrics_cache","studio-catalog"})Empty(Guard(paths.Data,d));
        progress(96,"Завершение");
        if(managed) {
            Empty(paths.Terminal);Empty(paths.Menu);
            paths.Unregister(root);
            File.Delete(Path.Combine(root,"echo.managed"));
        }
        bool leftSelf=false;
        if(self&&File.Exists(uninstall)){
            // Windows keeps a running executable mapped. Move just that file, without any shell scripts.
            try {
                string tmp=Path.Combine(Path.GetTempPath(),"ECHO-"+Guid.NewGuid().ToString("N")+".tmp");
                File.Move(uninstall,tmp);
            }catch(IOException){leftSelf=true;}catch(UnauthorizedAccessException){leftSelf=true;}
        }
        try{Empty(root);}catch(IOException){}catch(UnauthorizedAccessException){}
        progress(100,"Готово");
        if(leftSelf)return "После закрытия окна можно удалить оставшийся Uninstall.exe.";
        if(Directory.Exists(root))return "В папке остались изменённые или дополнительные файлы.";
        return "Папка программы удалена.";
    }
}
