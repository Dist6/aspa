using System;
using System.IO;
using System.Management;
using System.Text;
using System.Collections.Generic;

// Standalone, unprivileged reader. Never opens the hardware library or the control pipe.
static class Observe {
    static string Snapshot(){
        var fans=new SortedDictionary<string,string>(StringComparer.Ordinal);
        using(var query=new ManagementObjectSearcher(@"root\LibreHardwareMonitor",
            "SELECT Identifier, Name, Value FROM Sensor WHERE SensorType = 'Fan'")){
            query.Options.Timeout=TimeSpan.FromSeconds(3);
            using(var results=query.Get()){
                foreach(ManagementObject sensor in results)using(sensor){
                    string id=sensor["Identifier"] as string;
                    if(String.IsNullOrEmpty(id) || id.StartsWith("/gpu-nvidia/",StringComparison.OrdinalIgnoreCase))continue;
                    string name=(sensor["Name"] as string ?? "Fan").Replace('\t',' ').Replace('\r',' ').Replace('\n',' ').Trim();
                    if(name.Length==0)name="Fan";
                    if(name.Length>48)name=name.Substring(0,48);
                    object value=sensor["Value"];
                    if(value==null)continue;
                    double rpm=Convert.ToDouble(value);
                    if(!(rpm>=0 && rpm<=100000))continue;
                    fans[id]=Math.Round(rpm).ToString(System.Globalization.CultureInfo.InvariantCulture)+":"+name;
                    if(fans.Count>=64)break;
                }
            }
        }
        return "RPM\t"+String.Join("\t",fans.Values);
    }
    internal static int Run(){
        try{
            using(var input=Console.OpenStandardInput())
            using(var output=new StreamWriter(Console.OpenStandardOutput(),new UTF8Encoding(false))){
                output.AutoFlush=true;
                while(input.ReadByte()==1){
                    string line;
                    // This process cannot own a control channel. Stop a stuck WMI call
                    // before the UI allows a new reader to be launched.
                    using(var timeout=new System.Threading.Timer(_=>Environment.Exit(2),null,5000,-1)){
                        try{line=Snapshot();}catch(ManagementException){line="OFFLINE";}
                    }
                    output.WriteLine(line);
                    if(line=="OFFLINE")break;
                }
            }
            return 0;
        }catch{return 1;}
    }
}
