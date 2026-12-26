using System;

// PWM readback lags behind a command. Changing curve targets must not restart
// an unconfirmed sequence forever. RPM is checked separately for stalled fans.
sealed class Feedback {
    static bool Valid(int value,int minimum){
        return value==-1||value==-2||(value>=minimum && value<=100);
    }
    public static void ValidateTargets(int cpu,int rear,int front,int minRear,int minFront){
        if(!Valid(cpu,60)||!Valid(rear,Math.Max(25,minRear))||!Valid(front,Math.Max(25,minFront)))
            throw new InvalidOperationException("Invalid fan control batch");
    }
    int requested = -1;
    long mismatchSince = -1;
    const long SettleMs = 3000;
    public static int CpuDemand(int target,int temp,int start){
        if(temp>=75||temp<=0)throw new InvalidOperationException("CPU thermal guard");
        // Never command below the entry duty; ramp from 60 to 100 by 70 C.
        return Math.Min(100,Math.Max(Math.Max(60,start),Math.Max(target,60+(temp-60)*4)));
    }
    public void Reset() { requested = -1; mismatchSince = -1; }
    public bool NeedsWrite(int target, int measured, long now) {
        if (requested >= 0) {
            if (Math.Abs(requested - measured) <= 3) mismatchSince = -1;
            else if (mismatchSince < 0) mismatchSince = now;
            else if (now - mismatchSince >= SettleMs)
                throw new InvalidOperationException("PWM mismatch: requested " + requested + "%, measured " + measured + "%");
        }
        if (target == requested) return false;
        requested = target;
        if (mismatchSince < 0) mismatchSince = now;
        return true;
    }
}
