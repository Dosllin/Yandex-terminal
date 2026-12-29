using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using Mono.Cecil;

// Strict resolver. A failure must never fall back to the local GAC.
class ReferenceSet : IAssemblyResolver {
    public string Folder;
    private readonly Dictionary<string,AssemblyDefinition> assemblies = new Dictionary<string,AssemblyDefinition>();
    public AssemblyDefinition Resolve(AssemblyNameReference name) {
        return Resolve(name,new ReaderParameters());
    }
    public AssemblyDefinition Resolve(AssemblyNameReference name,ReaderParameters ignored) {
        AssemblyDefinition a=null;
        if(!assemblies.TryGetValue(name.Name,out a)) {
            a=AssemblyDefinition.ReadAssembly(Path.Combine(Folder,name.Name+".dll"),new ReaderParameters{AssemblyResolver=this});
            if(a.Name.FullName!=name.FullName) throw new Exception(a.Name.FullName+" != "+name.FullName);
            assemblies.Add(name.Name,a);
        }
        return a;
    }
    public void Dispose(){foreach(var a in assemblies.Values)a.Dispose();}
}
class Checker {
    static int Main(string[] args) {
        using(var resolver=new ReferenceSet{Folder=args[0]})
        using(var module=ModuleDefinition.ReadModule(args[1],new ReaderParameters{AssemblyResolver=resolver})){
            int bad=0,all=0;
            foreach(var r in module.GetTypeReferences().Cast<MemberReference>().Concat(module.GetMemberReferences())) {
                all++;
                if(r.Resolve()==null){Console.WriteLine("Missing: "+r.FullName);bad++;}
            }
            Console.WriteLine(Path.GetFileName(args[1])+"  types and members: "+all+"  missing: "+bad);
            return bad==0?0:1;
        }
    }
}
