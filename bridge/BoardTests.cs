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
        internal static bool WaitIsaBus(int timeout){return true;}
        internal static void ReleaseIsaBus(){}
    }
    sealed class Nct677X{
        internal ushort[] FAN_CONTROL_MODE_REG={0,1,2,3};
        internal byte bits;
        internal byte ReadByte(ushort address){return bits;}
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
        internal Nct677X _superIO=new Nct677X();
        internal ISensor[] Sensors;
        internal HardwareType HardwareType=HardwareType.Cpu;
        internal string Identifier="";
        internal IHardware[] SubHardware=new IHardware[0];
        internal void Update(){}
    }
}
static class ControllerCheck{
    internal static bool conflict;
    public static void EnsureExclusive(){if(conflict)throw new Exception("Another controller is open");}
}
sealed partial class Board {
    static void Check(bool ok,string name){if(!ok)throw new Exception(name);}
    public static void Main(){
        var b=new Board();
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
        Check(run("read").Split(' ').Length==14 && io.bits==0,"initial read");
        Check(run("set 60 40 5").StartsWith("WARN")&&channels[0].writes==0,"invalid third target");
        Check(run("set 60 40 40").StartsWith("WARN")&&io.bits==0,"blocked without read");
        run("read");
        run("set 60 40 40");
        Check(io.bits==13 && channels[0].sensor.Value==73,"CPU baseline and channels");
        for(int i=0;i<10000;i++)Check(!run("set 60 40 40").StartsWith("WARN"),"stable heartbeat");
        Check(channels[3].writes==1,"no duplicate writes");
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
        Console.WriteLine("PASS: simulated board commands, heartbeat, recovery, conflict and protection");
    }
}
