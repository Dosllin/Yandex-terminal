using System;
using System.IO;
using System.Reflection;

// Isolated migration check, with no writes to the actual desktop or installed copy.
class SetupUpgrade {
    const BindingFlags Flags = BindingFlags.Static|BindingFlags.NonPublic;
    static Type Setup;
    static void Redirect(string name,string folder) {
        var field=Setup.GetField(name,Flags);
        field.SetValue(null,folder);
        if((string)field.GetValue(null)!=folder)throw new Exception(name);
    }
    static void Retire() {Setup.GetMethod("RetireCompanion",Flags).Invoke(null,null);}
    static void Main(string[] args) {
        var sandbox=Path.Combine(Path.GetTempPath(),"echo-r3-"+Guid.NewGuid().ToString("N"));
        var root=Path.Combine(sandbox,"ECHO");
        Directory.CreateDirectory(root);
        Setup=Assembly.LoadFrom(Path.GetFullPath(args[0])).GetType("ECHOSetup",true);
        Redirect("Root",root);
        foreach(var folder in new[]{"StartFolder","Desktop","Fragments"})Redirect(folder,Path.Combine(sandbox,folder));
        string marker=Path.Combine(root,"echo.managed"),main=Path.Combine(root,"ECHO.exe"),old=Path.Combine(root,"ECHO-Connect.exe");
        File.WriteAllText(main,"preserve");
        File.Copy(args[1],old);
        Retire();
        if(!File.Exists(old))throw new Exception("Unmanaged directory");
        File.WriteAllText(marker,"ECHOTerminal/3");
        var fragmentFolder=Path.Combine(sandbox,"Fragments");
        Directory.CreateDirectory(fragmentFolder);
        var fragment=Path.Combine(fragmentFolder,"ECHO-Connect.json");
        var current=Path.Combine(fragmentFolder,"ECHO.json");
        File.WriteAllText(fragment,"{\"startingDirectory\":\""+root.Replace("\\","\\\\")+"\"}");
        File.WriteAllText(current,"preserve");
        Retire();
        Retire();
        if(File.Exists(old)||File.Exists(fragment)||File.ReadAllText(main)!="preserve"||File.ReadAllText(current)!="preserve")throw new Exception("Migration");
        File.WriteAllText(old,"unrelated");
        Retire();
        if(File.ReadAllText(old)!="unrelated")throw new Exception("Foreign file changed");
        foreach(var p in new[]{old,marker,main,current})File.Delete(p);
        Directory.Delete(fragmentFolder);
        Directory.Delete(root);
        Directory.Delete(sandbox);
        Console.WriteLine("OK: old companion and profile removed, main program, profile and unrelated files preserved");
    }
}
