// .NET Framework 4.8, x64. Only the helper requests elevation.
using System;
using System.IO;
using System.IO.Pipes;
using System.Diagnostics;
using System.Threading;
using System.Security.Principal;
using System.Security.Cryptography;
using System.Security.AccessControl;
using System.Runtime.InteropServices;
using System.Reflection;
using System.Linq;
using Microsoft.Win32;
using LibreHardwareMonitor.Hardware;

static class Sensors {
    // The hash manifest is compiled into this host. Keep verified files open
    // read-only until the board session ends, including lazy dependency loads.
    sealed class Components : IDisposable {
        readonly System.Collections.Generic.List<FileStream> files=new System.Collections.Generic.List<FileStream>();
        public Assembly Load(){
            string folder=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"hardware");
            using(var hash=SHA256.Create())
            using(var manifest=new StreamReader(typeof(Sensors).Assembly.GetManifestResourceStream("hardware.sha256"))){
                string line;
                while((line=manifest.ReadLine())!=null){
                    var fields=line.Split(' ');
                    string path=Path.Combine(folder,fields[1]);
                    var file=File.OpenRead(path);
                    files.Add(file);
                    if(BitConverter.ToString(hash.ComputeHash(file)).Replace("-","")!=fields[0])
                        throw new InvalidDataException("Hardware component changed: "+fields[1]);
                }
            }
            var library=Assembly.LoadFrom(Path.Combine(folder,"LibreHardwareMonitorLib.dll"));
            AppDomain.CurrentDomain.AssemblyResolve+=(sender,e)=>e.Name==library.FullName?library:null;
            return library;
        }
        public void Dispose(){foreach(var file in files)file.Dispose();}
    }
    static int Preflight(bool checkControllers){
        try{
            if(checkControllers)ControllerCheck.EnsureExclusive();
            using(var components=new Components()){
                var library=components.Load();
                // Resolve metadata only. Never construct Computer or open hardware.
                library.GetType("LibreHardwareMonitor.Hardware.Computer",true);
                if(!checkControllers){
                    foreach(var file in Directory.GetFiles(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"hardware"),"*.dll")){
                        AssemblyName.GetAssemblyName(file);
                    }
                }
            }
            return 0;
        }catch(Exception e){
            bool conflict=e.Message.StartsWith("Another controller is open: ",StringComparison.Ordinal);
            Console.WriteLine(conflict ? e.Message : "Check the hardware folder next to Aspa.Sensors.exe.");
            return conflict?10:11;
        }
    }
    [DllImport("kernel32.dll")] static extern bool GetNamedPipeClientProcessId(IntPtr pipe, out uint pid);
    static int Main(string[] args) {
        if(args.Length==1 && args[0]=="--observe")return Observe.Run();
        if(args.Length==1 && args[0]=="--verify")return Preflight(false);
        if(args.Length==1 && args[0]=="--preflight")return Preflight(true);
        uint parent;
        if (args.Length != 2 || !UInt32.TryParse(args[0],out parent) ||
            !System.Text.RegularExpressions.Regex.IsMatch(args[1],@"^Aspa[A-Za-z0-9]{10,60}$")) return 1;
        try {
            var user=WindowsIdentity.GetCurrent().User;
            var acl=new PipeSecurity();
            acl.SetAccessRuleProtection(true,false);
            acl.AddAccessRule(new PipeAccessRule(user,PipeAccessRights.FullControl,AccessControlType.Allow));
            using(var pipe=new NamedPipeServerStream(args[1],PipeDirection.InOut,1,PipeTransmissionMode.Byte,PipeOptions.Asynchronous,4096,4096,acl)) {
                var pending=pipe.BeginWaitForConnection(null,null);
                if(!pending.AsyncWaitHandle.WaitOne(10000)) return 2;
                pipe.EndWaitForConnection(pending);
                uint client;
                if(!GetNamedPipeClientProcessId(pipe.SafePipeHandle.DangerousGetHandle(),out client)||client!=parent) return 3;
                var output=new StreamWriter(pipe){AutoFlush=true};
                try {
                    ControllerCheck.EnsureExclusive();
                    using(var components=new Components()){
                        components.Load();
                        return Board.Run(new StreamReader(pipe),output);
                    }
                } catch(Exception e){ output.WriteLine("ERROR "+e.GetBaseException().Message);return 4; }
            }
        }catch{return 5;}
    }
}

sealed partial class Board {
    readonly Computer pc=new Computer{IsCpuEnabled=true,IsMotherboardEnabled=true};

    readonly bool[] owns=new bool[4];
    readonly bool[] reportedExternal=new bool[4];
    readonly int[] baseline=new int[4];
    readonly Stopwatch clock=Stopwatch.StartNew();
    readonly Feedback[] feedback={new Feedback(),null,new Feedback(),new Feedback()};
    IHardware chip,cpu;
    const string Prefix="/lpc/nct6687d/0/";
    static readonly int[] Channels={0,2,3};
    // Identifiers belong to the current update. Resolve them in a single pass
    // so each identifier is formatted once, even when all fans are active.
    void IndexSensors(){
        foreach(var item in chip.Sensors){
            switch(item.Identifier.ToString()){
                case Prefix+"fan/0": if(fans[0]==null)fans[0]=item;break;
                case Prefix+"fan/2": if(fans[2]==null)fans[2]=item;break;
                case Prefix+"fan/3": if(fans[3]==null)fans[3]=item;break;
                case Prefix+"control/0": if(controls[0]==null)controls[0]=item;break;
                case Prefix+"control/2": if(controls[2]==null)controls[2]=item;break;
                case Prefix+"control/3": if(controls[3]==null)controls[3]=item;break;
                case Prefix+"temperature/0": if(boardTemp==null)boardTemp=item;break;
            }
        }
    }
    ISensor Sensor(string kind,int id){
        if(kind=="fan" && fans[id]!=null)return fans[id];
        if(kind=="control" && controls[id]!=null)return controls[id];
        if(kind=="temperature" && boardTemp!=null)return boardTemp;
        throw new InvalidOperationException("Missing sensor "+Prefix+kind+"/"+id);
    }
    int Value(string kind,int id){
        var v=Sensor(kind,id).Value;
        return v.HasValue?(int)Math.Round(v.Value):-1;
    }
    int Temp(){
        var t=cpuTemp==null?null:cpuTemp.Value;
        return t.HasValue&&t>0&&t<130?(int)Math.Round(t.Value):-1;
    }
    // _superIO and FAN_CONTROL_MODE_REG are readonly in the pinned LHM build.
    // Bind once per board, but lock and read the live mode bit on every check.
    sealed class ModeReader {
        readonly ushort[] regs;
        readonly Func<int,bool> wait;
        readonly Action release;
        readonly Func<ushort,byte> read;
        internal ModeReader(IHardware hardware){
            const BindingFlags flags=BindingFlags.NonPublic|BindingFlags.Instance;
            const BindingFlags stat=BindingFlags.Public|BindingFlags.NonPublic|BindingFlags.Static;
            var io=hardware.GetType().GetField("_superIO",flags).GetValue(hardware);
            var type=io.GetType();
            if(type.Name!="Nct677X")throw new Exception("Unknown controller");
            regs=(ushort[])type.GetField("FAN_CONTROL_MODE_REG",flags).GetValue(io);
            var locks=type.Assembly.GetType("LibreHardwareMonitor.Hardware.Mutexes");
            wait=(Func<int,bool>)locks.GetMethod("WaitIsaBus",stat).CreateDelegate(typeof(Func<int,bool>));
            release=(Action)locks.GetMethod("ReleaseIsaBus",stat).CreateDelegate(typeof(Action));
            read=(Func<ushort,byte>)type.GetMethod("ReadByte",flags).CreateDelegate(typeof(Func<ushort,byte>),io);
        }
        internal bool IsManual(int id){
            if(!wait(100))throw new Exception("ISA bus busy");
            try{
                byte mode=read(regs[id]);
                if(mode==255)throw new Exception("Invalid controller mode");
                return (mode&(1<<id))!=0;
            }finally{release();}
        }
    }
    ModeReader modes;
    bool IsManual(int id){
        if(id!=0&&id!=2&&id!=3)throw new Exception("Unknown controller");
        if(modes==null)modes=new ModeReader(chip);
        return modes.IsManual(id);
    }
    // Only cache within a single hardware sample. Never reuse a reading across updates.
    readonly ISensor[] fans=new ISensor[4],controls=new ISensor[4];
    ISensor cpuTemp,boardTemp;
    bool wrote;
    void RefreshChip(){
        chip.Update();
        Array.Clear(fans,0,4);
        Array.Clear(controls,0,4);
        boardTemp=null;
        IndexSensors();
    }
    long chipMs,cpuMs,checksMs;
    void Refresh(){
        long start=clock.ElapsedMilliseconds;
        RefreshChip();
        long afterChip=clock.ElapsedMilliseconds;
        chipMs=afterChip-start;
        RefreshCpu();
    }
    void RefreshCpu(){
        long afterChip=clock.ElapsedMilliseconds;
        // The CPU scan visits multiple cores and can be starved by runnable
        // work on each one. Keep the boost local to this one blocking call.
        // Never elevate the process or leave the pipe loop at higher priority.
        Thread sampler=Thread.CurrentThread;
        bool boosted=false;
        try{
            try{
                if(sampler.Priority==ThreadPriority.Normal){
                    sampler.Priority=ThreadPriority.AboveNormal;
                    boosted=true;
                }
            }catch(ThreadStateException){}catch(System.Security.SecurityException){}
            cpu.Update();
        }finally{
            if(boosted)sampler.Priority=ThreadPriority.Normal;
        }
        cpuMs=clock.ElapsedMilliseconds-afterChip;
        cpuTemp=null;
        foreach(var sensor in cpu.Sensors){
            if(sensor.Name=="Core (Tctl/Tdie)"){cpuTemp=sensor;break;}
        }
    }
    long requestStart;
    void CheckSafety(int trial=-1){
        int temperature=Temp(),board=Value("temperature",0);
        if(temperature<=0||board<=0)throw new Exception("Missing CPU temperature");
        if(temperature>=80||board>=80)throw new Exception("Temperature guard: CPU "+temperature+" C, board "+board+" C");
        foreach(int id in Channels)
            if(id!=trial && Value("fan",id)<(owns[id]?250:1))throw new Exception("No RPM on channel "+id);
        long beforeChecks=clock.ElapsedMilliseconds;
        ControllerCheck.EnsureExclusive();
        checksMs=clock.ElapsedMilliseconds-beforeChecks;
        if(clock.ElapsedMilliseconds-requestStart>=1500)
            throw new Exception("Control paused after timeout");
    }
    // 0 = firmware, 1 = this session, 2 = manual before Aspa started.
    int Mode(int id) {
        bool manual=IsManual(id);
        reportedExternal[id]=manual&&!owns[id];
        return !manual ? 0 : owns[id]?1:2;
    }
    // ASCII decimal on the wire, independent of Windows number formatting.
    // One separator, sign and up to ten digits per Int32. Reuse the storage
    // only. Every field is read and formatted again for each report.
    readonly char[] report=new char[14*12];
    void Field(ref int cursor,int value){
        if(cursor!=0)report[cursor++]=' ';
        if(value<0)report[cursor++]='-';
        uint magnitude=(uint)Math.Abs((long)value);
        int start=cursor;
        do{
            report[cursor++]=(char)('0'+magnitude%10);
            magnitude/=10;
        }while(magnitude!=0);
        for(int i=start,j=cursor-1;i<j;i++,j--){
            char tmp=report[i];report[i]=report[j];report[j]=tmp;
        }
    }
    string Report(){
        int cursor=0;
        Field(ref cursor,Temp());
        foreach(int id in Channels){
            Field(ref cursor,Value("fan",id));
            Field(ref cursor,Value("control",id));
        }
        foreach(int id in Channels)Field(ref cursor,Mode(id));
        Field(ref cursor,limits[2]);Field(ref cursor,limits[3]);
        Field(ref cursor,phase);Field(ref cursor,lastStable);
        return new string(report,0,cursor);
    }
    void Restore(int id){
        if(!owns[id])return;
        var c=Sensor("control",id).Control;
        wrote=true;
        c.SetDefault();
        // The bundled NCT6687D implementation can leave the manual bit set
        // when its saved bit was clear. Only re-arm if that bit is *still* set.
        for(int attempt=0;attempt<2 && IsManual(id);attempt++){
            try{c.SetSoftware(Math.Max(id==0?60:40,baseline[id]));}
            finally{c.SetDefault();}
        }
        if(IsManual(id))throw new Exception("Could not verify System on channel "+id);
        feedback[id].Reset();
        owns[id]=false;
    }
    readonly int[] limits={60,100,40,40};
    int trial=-1, phase, lastStable, prior;
    bool priorManual, finished;
    Calibration calibration;
    void StopTrial(){
        if(trial<0)return;
        int id=trial;
        trial=-1;
        var c=Sensor("control",id).Control;
        if(Value("fan",id)<250){
            c.SetSoftware(80);
            for(int n=0;n<7;n++){
                Thread.Sleep(250);RefreshChip();
                if(Value("fan",id)>=300)break;
            }
        }
        if(priorManual && Value("fan",id)>=250){
            c.SetSoftware(prior);
            bool confirmed=false;
            for(int n=0;n<5;n++){
                Thread.Sleep(250);RefreshChip();
                if(IsManual(id)&&Math.Abs(Value("control",id)-prior)<=3&&Value("fan",id)>=250){
                    confirmed=true;break;
                }
            }
            if(!confirmed)
                throw new Exception("Previous fan setting could not be confirmed");
            owns[id]=false;
            feedback[id].Reset();
        }else{
            Restore(id);
        }
    }
    void Trial(int id){
        wrote=true;
        if(finished)return; // Ignore duplicate heartbeats until the UI acknowledges.
        CheckSafety(trial);
        if(Temp()>=70||Value("temperature",0)>=70)throw new Exception("Calibration paused: CPU is warm");
        if(trial<0){
            if(owns[0]||owns[2]||owns[3])throw new Exception("Release active controls first");
            prior=Value("control",id);
            if(prior<40||prior>100||Value("fan",id)<300)throw new Exception("Start at 40% or higher with stable RPM");
            priorManual=IsManual(id);
            baseline[id]=prior;
            limits[id]=40;
            lastStable=0;
            calibration=new Calibration(clock.ElapsedMilliseconds);
            trial=id;
            owns[id]=true;
            Sensor("control",id).Control.SetSoftware(calibration.Duty);
        }else{
            if(trial!=id)throw new Exception("Calibration channel changed");
            int old=calibration.Duty;
            calibration.Sample(clock.ElapsedMilliseconds,Value("control",id),Value("fan",id));
            if(old!=calibration.Duty)Sensor("control",id).Control.SetSoftware(calibration.Duty);
        }
        phase=calibration.Phase;lastStable=calibration.LastStable;
        if(!calibration.Running){
            StopTrial();
            if(Value("fan",id)<250)throw new Exception("Check fan rotation");
            limits[id]=calibration.Floor;
            finished=true;
        }
    }
    void RestoreAll(){
        try{StopTrial();}finally{ReleaseChannels();}
    }
    void ReleaseChannels(){
        try{Restore(0);}finally{try{Restore(2);}finally{Restore(3);}}
    }
    void ValidateChannel(int id,int target){
        if(target==-1)return;
        var channel=Sensor("control",id);
        int measured=Value("control",id);
        if(channel.Control==null||measured<=0||measured>100)
            throw new Exception("Invalid control reading on channel "+id);
        if(owns[id] && target>0 && !IsManual(id))
            throw new Exception("Control returned to firmware on channel "+id+". Check other controllers before applying again.");
        if(!owns[id] && target>0 && !reportedExternal[id] && IsManual(id))
            throw new Exception("New manual control on channel "+id+". Check other controllers before applying again.");
    }
    void Set(int id,int target){
        if(id!=0&&id!=2&&id!=3) throw new InvalidOperationException();
        if(target==-1){Restore(id);return;}
        var c=Sensor("control",id).Control;
        if(!owns[id])baseline[id]=Value("control",id);
        if(c==null||baseline[id]<=0||baseline[id]>100)
            throw new Exception("Invalid channel state");
        if(target==-2){
            // Explicit System request for a previously manual channel.
            if(!owns[id]&&IsManual(id)){
                owns[id]=true;
                c.SetSoftware(Math.Max(id==0?60:40,baseline[id]));
            }
            Restore(id);
            return;
        }
        if(target<limits[id]||target>100)throw new Exception("Invalid control request");
        if(id==0){
            int t=Math.Max(Temp(),Value("temperature",0));
            target=Feedback.CpuDemand(target,t,baseline[0]);
        }
        try {
            if(!feedback[id].NeedsWrite(target,Value("control",id),clock.ElapsedMilliseconds))return;
        } catch(InvalidOperationException e){throw new Exception("Channel "+id+" "+e.Message);}
        owns[id]=true;
        wrote=true;
        c.SetSoftware(target);
    }
    void UpdateControl(string line){
        if(line=="read"){RestoreAll();finished=false;phase=lastStable=0;return;}
        string[] args=line.Split(' ');
        int rear,front,processor;
        if(args.Length!=4||args[0]!="set"||!Int32.TryParse(args[1],out processor)||!Int32.TryParse(args[2],out rear)||!Int32.TryParse(args[3],out front))
            throw new Exception("Bad command");
        if(processor==-1&&rear==-3&&front==-1){Trial(2);return;}
        if(processor==-1&&front==-3&&rear==-1){Trial(3);return;}
        if(trial>=0)throw new Exception("Calibration cancelled");
        CheckSafety();
        // Reject a bad batch before touching even the first channel.
        Feedback.ValidateTargets(processor,rear,front,limits[2],limits[3]);
        ValidateChannel(0,processor);ValidateChannel(2,rear);ValidateChannel(3,front);
        if(clock.ElapsedMilliseconds-requestStart>=1500)throw new Exception("Control paused after timeout");
        Set(0,processor);Set(2,rear);Set(3,front);
    }
    static string Reason(Exception e){
        return e.GetBaseException().Message.Replace('\r',' ').Replace('\n',' ');
    }
    string Handle(string line,ref bool blocked){
        string reply;
        try{
            requestStart=clock.ElapsedMilliseconds;
            checksMs=0;
            wrote=trial>=0;
            Refresh();
            if(blocked && line!="read")throw new Exception("Control paused after timeout");
            UpdateControl(line);
            blocked=false;
            // Always read the chip back after a write. The CPU was already
            // sampled for this request before the safety checks. Only repeat
            // that expensive scan if the request spans a full polling period.
            if(wrote){
                RefreshChip();
                if(clock.ElapsedMilliseconds-requestStart>=500)RefreshCpu();
            }
            reply=Report();
        }catch(Exception e){
            long elapsed=clock.ElapsedMilliseconds-requestStart;
            RestoreAll();
            blocked=true;
            reply="WARN "+Reason(e);
            if(reply=="WARN Control paused after timeout")
                reply+=" | "+chipMs+","+cpuMs+","+checksMs+","+elapsed;
        }
        return reply;
    }
    int Serve(StreamReader input,StreamWriter output){
        if((string)Registry.GetValue(@"HKEY_LOCAL_MACHINE\HARDWARE\DESCRIPTION\System\BIOS","BaseBoardProduct","")!="MPG B550 GAMING PLUS (MS-7C56)")throw new Exception("Unsupported board");
        using(var mutex=new Mutex(false,@"Global\AspaMS7C56")){
            try{if(!mutex.WaitOne(0))throw new Exception("Busy");}catch(AbandonedMutexException){}
            try{
                pc.Open();
                cpu=pc.Hardware.First(h=>h.HardwareType==HardwareType.Cpu);
                chip=pc.Hardware.SelectMany(h=>h.SubHardware).First(h=>h.Identifier.ToString()=="/lpc/nct6687d/0");
                Refresh();
                output.WriteLine(Report());
                bool blocked=false;
                for(;;){
                    var request=input.ReadLineAsync();
                    // A stalled UI releases the hardware but does not kill the pipe.
                    if(!request.Wait(3500)){
                        RestoreAll();

                        blocked=true;
                        if(!request.Wait(60000))break;
                    }
                    string line=request.Result;
                    if(line==null||line=="quit")break;
                    output.WriteLine(Handle(line,ref blocked));
                }
                return 0;
            }finally{
                try{RestoreAll();}finally{pc.Close();mutex.ReleaseMutex();}
            }
        }
    }
    public static int Run(StreamReader input,StreamWriter output){return new Board().Serve(input,output);}
}
