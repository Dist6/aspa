// This test assembly has no reference to LibreHardwareMonitorLib.
// Deliberately fail if any test enters the real startup path.
using System;
using System.Collections.Generic;
using LibreHardwareMonitor.Hardware;
namespace LibreHardwareMonitor.Hardware {
    enum HardwareType{Cpu}
    sealed class Computer{
        public bool IsCpuEnabled,IsMotherboardEnabled;
        public IHardware[] Hardware{get{throw new Exception("No physical hardware");}}
        public void Open(){throw new Exception("No physical hardware");}
        public void Close(){}
    }
    static class Mutexes{
        internal static bool busy,held;
        internal static int locks,releases;
        internal static bool WaitIsaBus(int timeout){
            if(timeout!=100||held)throw new Exception("Unexpected bus wait");
            if(busy)return false;
            locks++;held=true;
            return true;
        }
        internal static void ReleaseIsaBus(){
            if(!held)throw new Exception("Unmatched bus release");
            releases++;held=false;
        }
    }
    sealed class Nct677X{
        internal readonly ushort[] FAN_CONTROL_MODE_REG={0,1,2,3};
        internal byte bits;
        internal int reads;
        internal byte ReadByte(ushort address){
            if(!Mutexes.held)throw new Exception("Read without bus lock");
            reads++;
            return bits;
        }
    }
    sealed class Channel{
        internal int id,writes,defaults;
        internal bool sticky;
        internal Nct677X io;
        internal ISensor sensor;
        internal void SetSoftware(int value){
            writes++;io.bits|=(byte)(1<<id);sensor.Value=value;
        }
        internal void SetDefault(){
            defaults++;
            if(sticky){sticky=false;return;}
            io.bits&=(byte)~(1<<id);
        }
    }
    sealed class ISensor{
        internal string Name="",Identifier="";
        internal float? Value;
        internal Channel Control;
    }
    sealed class IHardware{
        internal readonly Nct677X _superIO=new Nct677X();
        internal ISensor[] Sensors;
        internal HardwareType HardwareType=HardwareType.Cpu;
        internal string Identifier="";
        internal IHardware[] SubHardware=new IHardware[0];
        internal int updates;
        internal Action onUpdate;
        internal void Update(){updates++;if(onUpdate!=null)onUpdate();}
    }
}
static class ControllerCheck{
    internal static bool conflict;
    public static void EnsureExclusive(){if(conflict)throw new Exception("Another controller is open");}
}
sealed partial class Board {
    static void Check(bool ok,string name){if(!ok)throw new Exception(name);}
    static void CheckWireFormat(Board b){
        int cursor=0;
        int[] values={int.MinValue,int.MaxValue,-1,0,1,9,10,99,100,999,1000,9999,10000,100000};
        foreach(var value in values)b.Field(ref cursor,value);
        Check(new string(b.report,0,cursor)=="-2147483648 2147483647 -1 0 1 9 10 99 100 999 1000 9999 10000 100000","decimal wire format");
    }
    // Measure the steady-state host loop without opening hardware or a pipe.
    // Sensors, the driver and the process enumeration are test doubles here.
    static void Measure(Func<string,string> run,string command,string expected,int count){
        var process=System.Diagnostics.Process.GetCurrentProcess();
        var clock=new System.Diagnostics.Stopwatch();
        GC.Collect();
        var cpu=process.TotalProcessorTime;
        int gen0=GC.CollectionCount(0);
        long bytes=GC.GetAllocatedBytesForCurrentThread();
        clock.Start();
        for(int i=0;i<count;i++)Check(run(command)==expected,"simulated reply");
        clock.Stop();
        bytes=GC.GetAllocatedBytesForCurrentThread()-bytes;
        Console.WriteLine("{0} simulated '{1}' polls: {2} bytes/poll, {3} Gen0 collections, {4} ms CPU, {5} ms elapsed",
            count,command,bytes/count,GC.CollectionCount(0)-gen0,(process.TotalProcessorTime-cpu).TotalMilliseconds,clock.ElapsedMilliseconds);
        process.Dispose();
    }
    public static void Main(){
        var b=new Board();
        CheckWireFormat(b);
        var temp=new ISensor{Name="Core (Tctl/Tdie)",Value=45};
        b.cpu=new IHardware{Sensors=new[]{temp}};
        b.chip=new IHardware();
        var sensors=new List<ISensor>{new ISensor{Identifier=Prefix+"temperature/0",Value=38}};
        var channels=new Channel[4];var rpm=new ISensor[4];
        foreach(int i in new[]{0,2,3}){
            var control=new ISensor{Identifier=Prefix+"control/"+i,Value=i==0?73:52};
            var c=new Channel{id=i,io=b.chip._superIO,sensor=control};
            channels[i]=c;control.Control=c;
            rpm[i]=new ISensor{Identifier=Prefix+"fan/"+i,Value=1200};
            sensors.Add(control);sensors.Add(rpm[i]);
        }
        b.chip.Sensors=sensors.ToArray();
        var io=b.chip._superIO;
        bool blocked=false;
        Func<string,string> run=line=>b.Handle(line,ref blocked);
        const string initial="45 1200 73 1200 52 1200 52 0 0 0 40 40 0 0";
        Check(run("read")==initial && io.bits==0,"initial read");
        var replacement=new ISensor{Identifier=Prefix+"fan/3",Value=990};
        b.chip.Sensors[6]=replacement;
        Check(run("read")=="45 1200 73 1200 52 990 52 0 0 0 40 40 0 0","replace sensor");
        replacement.Value=null;
        Check(run("read")=="45 1200 73 1200 52 -1 52 0 0 0 40 40 0 0","missing RPM");
        replacement.Identifier=Prefix+"fan/1";
        Check(run("read").Contains("Missing sensor "+Prefix+"fan/3"),"removed sensor");
        b.chip.Sensors[6]=rpm[3];
        Check(run("read")==initial,"reconnected sensor");
        int priorReads=io.reads;
        Mutexes.busy=true;
        Check(run("read").Contains("ISA bus busy")&&io.reads==priorReads,"skip unlocked reads");
        Mutexes.busy=false;
        io.bits=255;
        Check(run("read").Contains("Invalid controller mode")&&!Mutexes.held,"release on invalid mode");
        io.bits=0;
        Check(run("read")==initial,"recheck current mode");
        Check(run("set 60 40 5").StartsWith("WARN")&&channels[0].writes==0,"invalid third target");
        Check(run("set 60 40 40").StartsWith("WARN")&&io.bits==0,"blocked without read");
        run("read");
        int cpuSamples=b.cpu.updates, chipSamples=b.chip.updates;
        run("set 60 40 40");
        Check(b.cpu.updates==cpuSamples+1 && b.chip.updates==chipSamples+2,"one CPU scan, verified chip readback");
        Check(io.bits==13 && channels[0].sensor.Value==73,"CPU baseline and channels");
        priorReads=io.reads;
        Measure(run,"set 60 40 40","45 1200 73 1200 40 1200 40 1 1 1 40 40 0 0",10000);
        Check(io.reads-priorReads==60000,"fresh validation and mode report on every heartbeat");
        Check(channels[3].writes==1,"no duplicate writes");
        Check(b.cpu.updates==cpuSamples+10001,"fresh CPU sample on every heartbeat");
        io.bits=5;
        Check(run("set 80 70 40").Contains("returned to firmware") && io.bits==0&&channels[0].writes==1,"lost last channel, no partial write");
        run("read");run("set 60 40 40");
        channels[3].sticky=true;
        run("read");
        Check(io.bits==0&&channels[3].defaults>=3,"sticky manual bit");
        run("set -1 40 40");rpm[2].Value=0;
        Check(run("set -1 40 40").Contains("No RPM")&&io.bits==0,"stall releases channels");
        rpm[2].Value=1200;run("read");run("set 60 40 40");
        temp.Value=76;
        Check(run("set 60 40 40").Contains("thermal")&&io.bits==0,"thermal guard");
        temp.Value=44;run("read");run("set -1 40 40");ControllerCheck.conflict=true;
        Check(run("set -1 40 40").Contains("Another controller")&&io.bits==0,"conflict releases");
        ControllerCheck.conflict=false;
        io.bits=8;run("read");
        Check(io.bits==8,"pre-existing manual remains");
        run("set -1 -1 -2");Check(io.bits==0,"explicit System");
        Measure(run,"read",run("read"),10000);
        var thread=System.Threading.Thread.CurrentThread;
        var original=thread.Priority;
        bool boosted=false;
        b.cpu.onUpdate=()=>{boosted=thread.Priority==System.Threading.ThreadPriority.AboveNormal;};
        run("set -1 -1 40");
        Check((original!=System.Threading.ThreadPriority.Normal||boosted)&&thread.Priority==original,"short CPU priority boost");
        b.cpu.onUpdate=()=>{throw new Exception("CPU update failed");};
        Check(run("set -1 -1 40").Contains("CPU update failed")&&io.bits==0&&thread.Priority==original,"restore on sensor exception");
        b.cpu.onUpdate=null;
        run("read");
        run("set -1 -1 40");
        b.cpu.onUpdate=()=>System.Threading.Thread.Sleep(1550);
        Check(run("set -1 -1 40").StartsWith("WARN Control paused after timeout | ")&&io.bits==0&&thread.Priority==original,"slow scan must still release");
        b.cpu.onUpdate=null;
        Check(run("set -1 -1 40").StartsWith("WARN")&&io.bits==0,"no rearm without read");
        run("read");
        Check(!run("set -1 -1 40").StartsWith("WARN")&&io.bits==8,"manual target after release");
        run("read");
        io.bits=8;
        int before=channels[3].writes;
        Check(run("set -1 40 40").Contains("New manual control")&&io.bits==8&&channels[3].writes==before,"external takeover before rearm");
        Check(Mutexes.locks==io.reads&&io.reads==Mutexes.releases&&!Mutexes.held,"one bus lock per mode read");
        Console.WriteLine("PASS: live sensor lookup, mode locking, missing readings and wire format");
        Console.WriteLine("PASS: scoped sampling priority, failure and real 1550 ms delay");
        Console.WriteLine("PASS: simulated board commands, heartbeat, recovery, conflict and protection");
    }
}
