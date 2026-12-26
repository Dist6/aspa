using System;
static class FeedbackTests {
    static void Check(bool value){if(!value)throw new Exception("Assertion failed");}
    static void Main(){
        Feedback.ValidateTargets(-2,-1,25,40,25);
        Feedback.ValidateTargets(60,40,100,40,40);
        foreach(var bad in new[]{new[]{59,40,40},new[]{70,-3,40},new[]{60,40,39},new[]{100,40,101}}){
            bool refused=false;
            try{Feedback.ValidateTargets(bad[0],bad[1],bad[2],40,40);}catch(InvalidOperationException){refused=true;}
            Check(refused);
        }
        Console.WriteLine("PASS: invalid speed batches rejected");
        var manual=new Feedback();
        Check(manual.NeedsWrite(40,60,0));
        for(int i=1;i<=345600;i++)Check(!manual.NeedsWrite(40,39+i%3,i*500L));
        Check(manual.NeedsWrite(55,40,172800500));
        Check(manual.NeedsWrite(40,55,172801000));
        Console.WriteLine("PASS: 345600 manual 40% polls and target changes");
        var stable=new Calibration(0);
        for(int ms=500;ms<=22500;ms+=500)stable.Sample(ms,stable.Duty,500);
        Check(stable.Phase==6 && stable.LastStable==20 && stable.Floor==25);
        var stall=new Calibration(0);
        for(int ms=500;ms<=13500;ms+=500)stall.Sample(ms,stall.Duty,600);
        stall.Sample(14000,25,0);
        Check(stall.Phase==7 && stall.LastStable==30 && stall.Floor==35);
        var noisy=new Calibration(0);
        for(int ms=500;ms<=4500;ms+=500)noisy.Sample(ms,40,ms==4000?480:820);
        Check(noisy.Phase==7 && noisy.Floor==40);
        Console.WriteLine("PASS: stable floor, stall and unstable RPM");
        var f=new Feedback();
        Check(f.NeedsWrite(70,40,0));
        Check(!f.NeedsWrite(70,41,500));
        Check(!f.NeedsWrite(70,68,2750));
        Check(!f.NeedsWrite(70,70,6000));
        Check(f.NeedsWrite(80,70,6100));
        Check(f.NeedsWrite(81,70,7000));
        bool rejected=false;
        try{f.NeedsWrite(82,70,9150);}catch(InvalidOperationException){rejected=true;}
        Check(rejected);
        f.Reset();
        Check(f.NeedsWrite(70,60,12000));
        Check(Feedback.CpuDemand(65,55,72)==72);
        Check(Feedback.CpuDemand(60,65,57)==80);
        Check(Feedback.CpuDemand(60,71,57)==100);
        bool released=false;
        try{Feedback.CpuDemand(80,76,60);}catch(InvalidOperationException){released=true;}
        Check(released);
        Console.WriteLine("PASS: CPU ramp, baseline and thermal guard");
        Console.WriteLine("PASS: delayed feedback, no duplicate writes, persistent mismatch, reset");
    }
}
