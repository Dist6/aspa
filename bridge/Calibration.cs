using System;

// A running-speed test, not a cold-start test. No zero-duty command.
sealed class Calibration {
    public const int LowestTrial = 20;
    public const int Step = 5;
    public int Duty { get; private set; }
    public int LastStable { get; private set; }
    public int Phase { get; private set; }
    public int Floor {get {return LastStable == 0 ? 40 : Math.Min(40, LastStable+Step);}}
    public bool Running {get{return Phase>=1 && Phase<=5;}}
    int min, max, count;
    long since;
    public Calibration(long now) { Begin(40,now); }
    void Begin(int target,long now){
        since=now; Duty=target; min=Int32.MaxValue; max=count=0;
        Phase=1+(40-target)/Step;
    }
    public void Sample(long now,int measured,int rpm){
        if(!Running)return;
        if(rpm<250){Phase=7;return;}
        long elapsed=now-since;
        if(elapsed<2400)return;
        if(Math.Abs(measured-Duty)>3){
            if(elapsed>=4000)throw new InvalidOperationException("Calibration: duty not confirmed");
            return;
        }
        count++; min=Math.Min(min,rpm);max=Math.Max(max,rpm);
        if(elapsed>7500)throw new InvalidOperationException("Calibration: missing samples");
        if(elapsed<4500 || count<4)return;
        if(max-min>Math.Max(70,min/5)){Phase=7;return;}
        LastStable=Duty;
        if(Duty==LowestTrial){Phase=6;return;}
        Begin(Duty-Step,now);
    }
}
