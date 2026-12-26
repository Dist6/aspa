using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
static class ControllerCheckTests {
    static void Main(){
        foreach(string name in new[]{"FanControl","MSIAfterburner","ArgusMonitor","LibreHardwareMonitor","OpenHardwareMonitor","HWiNFO64"}){
            if(ControllerCheck.Match(name.ToLowerInvariant()+".EXE")!=name ||
               ControllerCheck.Match("folder/"+name+".exe")!=name || ControllerCheck.Match(name)!=name || ControllerCheck.Match(name+"2.exe")!=null)
                throw new Exception(name);
            foreach(string sample in new[]{name,@"C:\folder\"+name.ToUpperInvariant()+".EXE",name+"2.exe",name+".dll","other.exe"}){
                var ptr=Marshal.StringToHGlobalUni(sample);
                try{
                    if(ControllerCheck.MatchSlice(ptr,sample.Length)!=ControllerCheck.Match(sample))
                        throw new Exception(sample);
                }finally{Marshal.FreeHGlobal(ptr);}
            }
        }
        Console.WriteLine("PASS: all six controller names");
        bool basic;
        try { basic=ControllerCheck.CheckBasic(); }
        catch(InvalidOperationException e){
            if(!e.Message.StartsWith("Another controller is open: ",StringComparison.Ordinal))throw;
            try{ControllerCheck.CheckSnapshot();}
            catch(InvalidOperationException other){
                if(other.Message!=e.Message)throw;
                Console.WriteLine("PASS: both paths blocked control. "+e.Message);
                return;
            }
            throw;
        }
        Console.WriteLine("Basic supported: "+basic);
        ControllerCheck.CheckSnapshot();
        ControllerCheck.EnsureExclusive();
        var p=Process.GetCurrentProcess();
        int count=basic?2000:20;
        long before=GC.GetTotalMemory(true);
        int gen0=GC.CollectionCount(0);
        var cpu=p.TotalProcessorTime;
        var t=Stopwatch.StartNew();
        for(int i=0;i<count;i++)ControllerCheck.EnsureExclusive();
        t.Stop();
        Console.WriteLine("{0} checks: wall {1} ms, CPU {2} ms", count,t.ElapsedMilliseconds,(p.TotalProcessorTime-cpu).TotalMilliseconds);
        Console.WriteLine("Gen0 collections: "+(GC.CollectionCount(0)-gen0));
        Console.WriteLine("Managed bytes after GC: {0} -> {1}",before,GC.GetTotalMemory(true));
    }
}
