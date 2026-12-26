using System;
using System.Runtime.InteropServices;

// One process-only snapshot per safety check. Never cache the result across commands.
static class ControllerCheck {
    const uint Processes = 2;
    const int NoMoreFiles = 18;
    static readonly string[] Controllers = {
        "FanControl", "MSIAfterburner", "ArgusMonitor", "LibreHardwareMonitor",
        "OpenHardwareMonitor", "HWiNFO64"
    };

    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    struct ProcessEntry {
        public uint size, usage, pid;
        public UIntPtr heap;
        public uint module, threads, parent;
        public int priority;
        public uint flags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=260)]
        public string image;
    }
    [DllImport("kernel32.dll", SetLastError=true)]
    static extern IntPtr CreateToolhelp32Snapshot(uint flags,uint pid);
    [DllImport("kernel32.dll", SetLastError=true, ExactSpelling=true)]
    static extern bool Process32FirstW(IntPtr snapshot,ref ProcessEntry entry);
    [DllImport("kernel32.dll", SetLastError=true, ExactSpelling=true)]
    static extern bool Process32NextW(IntPtr snapshot,ref ProcessEntry entry);
    [DllImport("kernel32.dll")]
    static extern bool CloseHandle(IntPtr handle);

    internal static string Match(string image) {
        if(String.IsNullOrEmpty(image))throw new InvalidOperationException("Missing process name");
        int separator=Math.Max(image.LastIndexOf('\\'),image.LastIndexOf('/'));
        if(separator>=0)image=image.Substring(separator+1);
        int len=image.EndsWith(".exe",StringComparison.OrdinalIgnoreCase)?image.Length-4:image.Length;
        foreach(string name in Controllers)
            if(name.Length==len && String.Compare(image,0,name,0,len,StringComparison.OrdinalIgnoreCase)==0)
                return name;
        return null;
    }
    // Compare the UTF-16 slice in the validated snapshot. Avoid allocating a
    // managed copy of every running process name on every control heartbeat.
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
    static extern int CompareStringOrdinal(IntPtr left,int length,string right,int count,bool ignoreCase);
    static bool EqualsName(IntPtr image,int length,string name){
        if(length!=name.Length)return false;
        int result=CompareStringOrdinal(image,length,name,length,true);
        if(result==0)throw new InvalidOperationException("Cannot compare controller name");
        return result==2;
    }
    internal static string MatchSlice(IntPtr image,int length){
        int start=0;
        for(int i=length-1;i>=0;i--){
            char ch=(char)Marshal.ReadInt16(image,i*2);
            if(ch=='\\'||ch=='/'){start=i+1;break;}
        }
        image=IntPtr.Add(image,2*start);
        length-=start;
        if(length<=0)throw new InvalidOperationException("Missing process name");
        if(length>=4 && EqualsName(IntPtr.Add(image,2*(length-4)),4,".exe"))length-=4;
        foreach(string name in Controllers)
            if(EqualsName(image,length,name))return name;
        return null;
    }
    static Exception Failed(int error) {
        return new InvalidOperationException("Cannot check other fan controllers (Windows "+error+")");
    }
    // Windows 11 26100.4770+: SYSTEM_BASICPROCESS_INFORMATION (x64).
    // Unlike the full process list this does not collect every thread's timing data.
    [DllImport("ntdll.dll")]
    static extern int NtQuerySystemInformation(int kind,IntPtr buffer,int capacity,out int used);
    const int BasicProcesses=252, LengthMismatch=unchecked((int)0xC0000004);
    static int capacity=64*1024;
    internal static bool CheckBasic(){
        if(IntPtr.Size!=8)return false;
        const int header=48;
        for(int attempt=0;attempt<3;attempt++){
            IntPtr buffer=Marshal.AllocHGlobal(capacity);
            try{
                int used;
                int status=NtQuerySystemInformation(BasicProcesses,buffer,capacity,out used);
                if(status==LengthMismatch && capacity<1024*1024){capacity*=2;continue;}
                if(status!=0 || used<header || used>capacity)return false;
                int offset=0;
                bool foundSelf=false;
                for(;;){
                    IntPtr item=IntPtr.Add(buffer,offset);
                    int next=Marshal.ReadInt32(item);
                    long pid=Marshal.ReadInt64(item,8);
                    int bytes=(ushort)Marshal.ReadInt16(item,32);
                    long name=Marshal.ReadInt64(item,40);
                    if(bytes==0){
                        if(pid!=0)return false;
                    }else{
                        if((bytes&1)!=0 || name<buffer.ToInt64() || name>buffer.ToInt64()+used-bytes)return false;
                        var image=new IntPtr(name);
                        if(pid==self)foundSelf=EqualsName(image,bytes/2,selfImage);
                        string conflict=MatchSlice(image,bytes/2);
                        if(conflict!=null)throw new InvalidOperationException("Another controller is open: "+conflict);
                    }
                    if(next==0)return foundSelf;
                    if(next<header || next>used-offset-header)return false;
                    offset+=next;
                }
            }finally{Marshal.FreeHGlobal(buffer);}
        }
        return false;
    }
    [DllImport("kernel32.dll")]
    static extern uint GetCurrentProcessId();
    static readonly string selfImage=System.IO.Path.GetFileName(typeof(ControllerCheck).Assembly.Location);
    static readonly uint self=GetCurrentProcessId();
    public static void EnsureExclusive(){
        if(CheckBasic())return;
        CheckSnapshot();
    }
    internal static void CheckSnapshot(){
        var snapshot=CreateToolhelp32Snapshot(Processes,0);
        if(snapshot==new IntPtr(-1))throw Failed(Marshal.GetLastWin32Error());
        try{
            var entry=new ProcessEntry{size=(uint)Marshal.SizeOf(typeof(ProcessEntry))};
            if(!Process32FirstW(snapshot,ref entry))throw Failed(Marshal.GetLastWin32Error());
            do{
                string conflict=Match(entry.image);
                if(conflict!=null)throw new InvalidOperationException("Another controller is open: "+conflict);
            }while(Process32NextW(snapshot,ref entry));
            int error=Marshal.GetLastWin32Error();
            if(error!=NoMoreFiles)throw Failed(error);
        }finally{CloseHandle(snapshot);}
    }
}
