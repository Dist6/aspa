slint::slint! {
    #[edition = "1.19"]
    export struct Row {
        name:string, rpm:string, mode:string, level:string, pct:int, floor:int, applying:bool, target:int
    }

    export struct Trace {
        degrees:int, upper:string, middle:string, lower:string, low:string, value:string, peak:string, trend:string, line:string, samples:[string], end:float
    }

    component T inherits Text {
        color:P.fg;
        font-size:14px;
        vertical-alignment:center;
        overflow:elide;
    }

    component Button inherits Rectangle {
        in property <string> label;
        in property <bool> active;
        in property <bool> enabled:true;
        callback hit();
        height:32px;
        border-radius:8px;
        opacity:enabled ? 1 : 0.44;
        animate background {
            duration:tap.pressed ? 0ms : 110ms;
            easing:cubic-bezier(0.23,1,0.32,1);
        }

        background:active ? (tap.pressed ? P.accent.darker(0.22) : tap.has-hover ? P.accent.darker(0.09) : P.accent) : tap.pressed ? P.dim : tap.has-hover ? P.track : P.surface;
        T {
            text:root.label;
            color:root.active ? white : P.fg;
            horizontal-alignment:center;
            font-size:14px;
            font-weight:600;
        }

        tap:=TouchArea {
            enabled:root.enabled;
            accessible-role:AccessibleRole.button;accessible-label:root.label;
            mouse-cursor:pointer;
            clicked=> {
                root.hit();
            }
        }

    }

    component Tabs inherits Rectangle {
        in property <[string]> items;
        in property <int> index;
        callback select(int);
        height:38px;
        border-radius:11px;
        background:P.surface;
        Rectangle {
            x:3px + root.index*self.width;
            width:(root.width - 6px)/root.items.length;
            height:root.height - 6px;
            border-radius:8px;
            background:P.accent;
            border-width:1px;
            border-color:P.accent;
            animate x,background { duration:145ms;easing:ease-out; }
        }
        for item[i] in items:Rectangle {
            width:(root.width - 6px)/root.items.length;
            x:3px + i*self.width;
            T {text:item;horizontal-alignment:center;font-size:13px;
                color:i==root.index ? white : P.muted;
                font-weight:i==root.index ? 600 : 400;}
            tab:=TouchArea {mouse-cursor:pointer;clicked=>{root.select(i);}}
        }
    }
    global P {
        in-out property <bool> dark;
        out property <color> bg:dark ? #16151d : #fff;
        out property <color> fg:dark ? #f7f6fe : #15192a;
        out property <color> muted:dark ? #b9b8c8 : #55617a;
        out property <color> surface:dark ? #292833 : #f0f4fc;
        out property <color> track:dark ? rgb(50,49,62) : #e5ecfb;
        out property <color> line:dark ? #32313b : #dfe5ee;
        out property <color> accent:dark ? #7946fc : #0965ff;
        out property <color> link:dark ? #bc9aff : rgb(6,85,234);
        out property <color> dim:dark ? #525164 : #a8b9d5;
        out property <color> warning:dark ? #efc898 : #984405;
    }
    component Link inherits Rectangle {
        in property <string> label;
        in property <bool> align-end;
        callback hit();
        T{x:0px;width:parent.width;text:root.label;color:P.link;font-size:14px;font-weight:600;horizontal-alignment:root.align-end ? right : left;}
        TouchArea{mouse-cursor:pointer;clicked=>{root.hit();}}
    }
    component Back inherits Rectangle {
        callback hit();
        border-radius:6px;background:tap.has-hover ? P.surface : transparent;
        Path{width:22px;height:22px;viewbox-width:24;viewbox-height:24;commands:"M11 4 L3 12 L11 20 M3 12 H21";stroke:P.fg;stroke-width:1.9px;fill:transparent;}
        tap:=TouchArea{accessible-role:AccessibleRole.button;accessible-label:"Back";mouse-cursor:pointer;clicked=>{root.hit();}}
    }
    component Help inherits Rectangle {
        width:22px;height:24px;
        callback hit();
        T{text:"?";font-weight:600;color:P.link;horizontal-alignment:center;}
        TouchArea{mouse-cursor:pointer;clicked=>{root.hit();}}
    }
    component Meter inherits Rectangle {
        in property <bool> direct;
        in property <int> amount;
        in property <bool> manual;
        in property <brush> paint:P.dark ? @linear-gradient(100deg,#6941fa,#9b59ff) : @linear-gradient(100deg,#0952ff,#008aff);
        background:P.track;border-radius:6px;
        Rectangle{x:0px;width:parent.width*clamp(root.amount,0,100)/100;border-radius:6px;background:root.manual ? root.paint : P.dim;
            animate width {duration:root.direct ? 0ms : 150ms;easing:cubic-bezier(0.2,0.8,0.25,1);}
            if root.manual && self.width>10px:Rectangle{x:parent.width - 8px;width:2px;height:10px;background:white;border-radius:1px;}
        }
    }
    component SectionTitle inherits T{x:0px;height:30px;font-size:14px;font-weight:600;color:P.link;}
    component Setting inherits Rectangle {
        in property <string> label;
        in property <string> value;
        in property <bool> toggle;
        in property <bool> help;
        callback explain();
        callback hit();
        height:48px;
        Rectangle {y:parent.height - 1px;height:1px;background:P.line;}
        caption:=T {x:0px;width:self.preferred-width;text:root.label;font-size:14px;font-weight:600;}
        if toggle && value!="Unavailable":TouchArea{x:0px;width:caption.width;mouse-cursor:pointer;clicked=>{root.hit();}}
        if help:Help{x:caption.width + 2px;hit=>{root.explain();}}
        if !toggle || value=="Unavailable":T {
            x:166px;width:204px;text:root.value;font-size:14px;color:P.muted;horizontal-alignment:right;
        }
        if toggle && value!="Unavailable":Rectangle {
            x:338px;width:32px;height:19px;border-radius:10px;
            background:root.value=="On" ? P.accent : P.dim;
            animate background {duration:130ms;}
            Rectangle {x:root.value=="On" ? 16px : 3px;width:13px;height:13px;
                background:white;border-radius:7px;animate x {duration:150ms;easing:ease-out;}}
        }
        if toggle && value!="Unavailable":TouchArea{
            x:caption.width + (root.help ? 26px : 0px);width:parent.width - self.x;
            mouse-cursor:pointer;accessible-role:AccessibleRole.button;accessible-label:root.label+" "+root.value;
            clicked=>{root.hit();}
        }
    }
    component Panel inherits Rectangle {
        border-radius:16px;
        background:P.bg;
        border-width:1px;
        border-color:P.line;
        drop-shadow-blur:18px;
        drop-shadow-offset-y:6px;
        drop-shadow-color:#0007;
    }

    component History inherits Panel {
        in property <Trace> data;
        in property <string> label;
        in property <string> span;
        in property <bool> pinned;
        in property <length> cross:-1px;
        in property <bool> paired;
        out property <bool> over: pointer.has-hover;
        width:360px;height:202px;
        border-radius:14px;drop-shadow-blur:26px;drop-shadow-color:#0c081e42;drop-shadow-offset-y:10px;
        T{x:16px;y:10px;width:129px;height:28px;text:root.label+"  "+root.data.value;font-weight:700;font-size:16px;}
        T{x:140px;y:10px;width:204px;height:28px;text:"Low "+root.data.low+"    Peak "+root.data.peak;color:P.muted;horizontal-alignment:right;font-size:13px;}
        Rectangle{x:68px;y:53px;width:274px;height:100px;
            for title[i] in [root.data.upper,root.data.middle,root.data.lower]:Rectangle{y:i*50px;height:1px;background:P.line;
                T{x:-62px;y:-11px;width:53px;height:22px;horizontal-alignment:right;text:root.data.peak=="—" ? "" : title;font-size:13px;color:P.muted;}
            }
            Path{width:100%;height:100%;viewbox-width:268;viewbox-height:90;
                commands:root.data.line;stroke:P.link;stroke-width:2px;fill:transparent;}
            if root.data.end>=0:Rectangle{x:parent.width*266/268 - 3px;y:root.data.end*parent.height/90 - 3px;
                width:6px;height:6px;border-radius:3px;background:P.link;}
            if root.data.peak=="—":Rectangle{background:P.bg;T{text:"Waiting for readings…";horizontal-alignment:center;color:P.muted;}}
            if (root.paired ? root.cross>=0px : pointer.has-hover && pointer.mouse-x>=68px && pointer.mouse-x<=342px && pointer.mouse-y>=53px && pointer.mouse-y<=153px) && root.data.samples.length>0:Rectangle{
                x:root.paired ? root.cross : pointer.mouse-x - 68px;width:1px;background:P.dim;
                Rectangle{x:clamp(-59px,-parent.x,156px - parent.x);y:1px;width:118px;height:24px;background:P.surface;border-radius:6px;
                    T{text:root.data.samples[clamp(round(((root.paired ? root.cross : pointer.mouse-x - 68px) - 2px)/270px*(root.data.samples.length - 1)),0,root.data.samples.length - 1)];horizontal-alignment:center;font-size:13px;}
                }
            }
        }
        T{x:68px;y:166px;height:22px;text:root.span+" ago";font-size:13px;color:P.muted;}
        T{x:126px;y:166px;width:160px;height:22px;text:root.paired ? "" : root.pinned ? "Esc to close" : "Click "+root.label+" to pin";horizontal-alignment:center;font-size:13px;color:P.muted;}
        T{x:288px;y:166px;height:22px;width:54px;text:"Now";horizontal-alignment:right;font-size:13px;color:P.muted;}
        pointer:=TouchArea{}
    }
    export component Aspa inherits Window {
        title:"Aspa";no-frame:true;
        out property <image> mark: @image-url("ui/aspa.svg");
        icon:mark;
        width:414px;
        height:518px;
        background:P.bg;
        default-font-family:"Segoe UI";
        in property <[Row]> rows;
        in property <[Trace]> traces;
        in property <[string]> profiles;
        in property <[string]> options;
        in property <bool> demo;
        in property <bool> connected;
        in property <bool> failed;
        in property <string> issue;
        in-out property <bool> delay-active;
        in-out property <int> delay-count;
        in property <bool> auto-updates;
        in-out property <bool> update-available;
        in property <int> blocker:-1;
        in property <int> current:-1;
        in-out property <bool> comparing;
        callback compare();
        in property <Trace> rpm-trace;
        in-out property <bool> curved:true;
        in-out property <bool> planning;
        in property <[string]> plan-names;
        in property <[string]> plan-details;
        in property <string> plan-title;
        in-out property <string> plan-name;
        in property <int> plan-index;
        in property <bool> plan-dirty;
        in property <string> applied-name;
        callback plan(int,int);
        pure callback curve-path(int,int,int,int,bool,int)->string;
        pure callback curve-speed(int,int,int,int,bool,int)->int;
        callback check-updates();
        callback releases();
        in-out property <bool> checking;
        in-out property <string> update-status:"Check for stable releases on GitHub.";

        in-out property <int> page:0;
        in property <string> gpu-range;
        in property <int> floor-pct:40;
        in property <string> activity;
        in-out property <int> stage:-2;
        in property <string> blocked;
        in property <string> result;
        in property <int> trial-duty;
        in property <int> trial-rpm;
        out property <int> minimum:demo ? 0 : selected==0 ? 60 : floor-pct;
        property <bool> case-fan:!demo && (selected==1 || selected==2);
        property <bool> low:case-fan && ((mode==1 && speed<40) || (mode==2 && points[0]<40));
        function request-apply(){if planning {plan(3,0);}else if low {panel=7;}else{apply();}}
        in property <bool> dirty;
        in property <bool> graphs;
        in property <bool> click-graphs;
        in property <bool> fahrenheit;
        in property <int> active;
        in property <int> startup;
        in property <int> interval;
        in property <int> history;
        in-out property <int> panel:0;
        in-out property <int> selected:0;
        in-out property <int> mode;
        in-out property <int> speed;
        in-out property <int> sensor;
        in-out property <[int]> points;
        in-out property <string> message;
        in-out property <length> anchor;
        in-out property <int> naming:-1;
        in-out property <string> draft-name;
        in-out property <int> operation;
        callback edit(int);
        callback adjust(int,int);
        callback apply();
        callback rename(int,string);
        callback action(int,string);
        callback option(int,int);
        callback choose(int);
        function keys-focus() {keys.focus();}
        function dismiss() {
            if comparing {comparing=false;return;} if loading!="" {loading="";return;} if tip!="" {tip="";return;} if panel==9 || panel==20 || panel==22 {panel=3;return;} if library {library=false;return;}
            if planning {planning=false;panel=16;return;}
            if panel==17 || panel==18 || panel==19 || panel==21 {panel=16;return;}
            if panel==16 {if plan-dirty {panel=21;}else{plan(0,0);}return;} pending=-1;clear-plot();if panel==6 {action(31,"");}
            panel=0;
            message="";
            naming=-1;
            keys.focus();
        }

        forward-focus:keys;
        keys:=FocusScope {
            key-pressed(e)=> {
                if(e.text==Key.Escape) {
                    root.dismiss();
                    return accept;
                }
                return reject;
            }
        }

        in-out property <bool> iris <=> P.dark;
        in property <string> version;
        in-out property <int> pinned:-1;
        in-out property <int> hovered:-1;
        property <bool> over-plot;
        property <bool> over-sensor;
        function clear-plot(){over-sensor=false;pinned=-1;hovered=-1;over-plot=false;}
        Timer{interval:150ms;running:root.hovered>=0 && root.pinned<0 && !root.over-sensor && !root.over-plot;
            triggered=>{root.hovered=-1;}}
        out property <int> plot:graphs && naming<0 && panel==0 && !library && tip=="" ? (pinned>=0 ? pinned : click-graphs ? -1 : hovered) : -1;
        in-out property <string> tip;
        in-out property <string> loading;
        Image{x:22px;y:14px;width:29px;height:29px;source:root.mark;colorize:P.accent;}
        T{x:57px;y:10px;height:36px;text:"Aspa";letter-spacing:-0.7px;font-size:18px;font-weight:700;}
        if demo:T{x:105px;y:15px;height:28px;text:"DEMO";font-size:10px;color:P.muted;}
        for d[i] in traces:Rectangle{
            x:143px + i*77px;y:12px;width:76px;height:34px;border-radius:6px;
            background:root.plot==i ? P.surface : transparent;
            T{x:4px;width:27px;text:i==0 ? "CPU" : "GPU";font-size:13px;color:P.muted;}
            T{x:32px;width:44px;text:d.value;font-size:14px;font-weight:700;}
            TouchArea{enabled:root.graphs;mouse-cursor:pointer;accessible-role:AccessibleRole.button;accessible-label:i==0 ? "CPU history" : "GPU history";
                changed has-hover=>{if self.has-hover {root.hovered=i;root.over-sensor=true;}else if root.hovered==i {root.over-sensor=false;}}
                clicked=>{if root.pinned==i {root.clear-plot();}else{root.pinned=i;root.hovered=-1;}}
            }
        }
        Rectangle{x:298px;y:12px;width:30px;height:32px;border-radius:7px;background:gear.has-hover ? P.surface : transparent;
            Path{width:18px;height:18px;viewbox-width:24;viewbox-height:24;stroke:P.muted;stroke-width:1.3px;fill:transparent;
                commands:"M10 2h4l.8 3 2 .9 2.7-1.3 2 3.5-2.3 2v3.8l2.3 2-2 3.5-2.7-1.3-2 .9-.8 3h-4l-.8-3-2-.9-2.7 1.3-2-3.5 2.3-2v-3.8l-2.3-2 2-3.5 2.7 1.3 2-.9z M15.2 12a3.2 3.2 0 1 1 -6.4 0a3.2 3.2 0 1 1 6.4 0";}
            if root.needs-attention || root.update-available:Rectangle{x:24px;y:3px;width:6px;height:6px;border-radius:3px;background:root.needs-attention ? P.warning : P.link;}
            gear:=TouchArea{accessible-role:AccessibleRole.button;accessible-label:"Settings";mouse-cursor:pointer;clicked=>{root.dismiss();root.page=0;root.panel=3;}}
        }
        Rectangle{y:56px;height:1px;background:P.line;}
        property <bool> needs-attention:!demo && (failed || (!observing && issue!=""));
        property <bool> unavailable:!demo && failed && !connected;
        if unavailable:Rectangle{
            x:22px;y:69px;width:370px;height:126px;border-radius:10px;background:P.surface;
            T{x:14px;y:10px;width:228px;height:32px;text:root.observing ? "No shared fan readings" : "Motherboard offline";font-weight:700;font-size:16px;}
            Button{x:245px;y:10px;width:112px;height:32px;label:"Reconnect";active:true;hit=>{root.action(20,"");}}
            T{x:14px;y:49px;width:341px;height:72px;text:root.issue;wrap:word-wrap;vertical-alignment:top;color:P.muted;}
        }
        property <length> row-height:rows.length==5 && !unavailable ? 74px : 69px;
        Flickable {
            x:22px;y:root.unavailable ? 204px : 57px;width:370px;height:root.unavailable ? 265px : 412px;
            content-height:max(self.height,root.rows.length*root.row-height - 2px);
            interactive:root.panel==0 && root.rows.length*root.row-height - 2px>self.height;
            for row[i] in root.rows:Rectangle{
                y:i*root.row-height + (root.row-height - 69px)/2;height:69px;width:370px;x:0px;
                if i+1<root.rows.length:Rectangle{y:root.row-height - (root.row-height - 69px)/2 - 1px;height:1px;background:P.line;}
                T{x:143px;y:3px;height:30px;width:93px;text:row.rpm;color:P.muted;font-size:13px;}
                T{x:235px;y:3px;height:30px;width:row.mode=="Device" || row.mode=="Read only" ? 135px : 116px;text:row.applying ? "Applying…" : row.mode=="Device" ? "GPU · Read only" : row.mode;horizontal-alignment:right;font-size:13px;font-weight:600;color:row.mode=="Paused" ? P.warning : row.applying ? P.link : row.mode=="System" || row.mode=="Device" || row.mode=="Read only" ? P.muted : P.link;}
                if row.mode!="Device" && row.mode!="Read only" && row.mode!="Paused":Path{x:359px;y:16px;width:10px;height:6px;viewbox-width:10;viewbox-height:6;commands:"M1 1 L5 5 L9 1";stroke:P.muted;stroke-width:1.2px;fill:transparent;}
                property <bool> staged:root.pending==i;
                property <int> shown:slide.pressed ? slide.draft : self.staged ? root.speed : row.applying ? row.target : row.pct;
                Meter{x:0px;y:36px;width:326px;height:19px;direct:slide.pressed || parent.staged || row.applying;manual:row.mode=="Manual" || row.applying || parent.staged || slide.pressed;amount:parent.shown;}
                T{x:328px;y:33px;width:42px;height:25px;text:slide.pressed || parent.staged || row.applying ? parent.shown+"%" : row.level;font-size:14px;font-weight:600;horizontal-alignment:right;}
                TouchArea{x:138px;y:0px;width:232px;height:32px;enabled:row.mode!="Read only" && row.mode!="Paused";mouse-cursor:pointer;clicked=>{root.dismiss();root.edit(i);}}
                slide:=TouchArea{x:0px;y:32px;width:326px;height:29px;
                    enabled:row.mode!="Device" && row.mode!="Paused" && row.mode!="Read only" && (root.demo || root.connected);
                    mouse-cursor:ew-resize;
                    property <int> draft:max(row.floor,round(clamp(self.mouse-x/self.width,0,1)*100));
                    pointer-event(e)=>{if e.kind==PointerEventKind.up && e.button==PointerEventButton.left && root.panel==0 {
                        root.dismiss();root.edit(i);
                        if root.panel==1 {root.mode=1;root.speed=clamp(self.draft,root.minimum,100);root.pending=i;root.panel=0;}
                    }}
                }
                name-box:=Rectangle{
                    x:-5px;y:4px;height:29px;width:139px;
                    background:rename-tap.has-hover ? P.surface : transparent;border-radius:6px;
                    T{x:5px;width:129px;text:row.name;font-size:14px;font-weight:600;color:rename-tap.has-hover ? P.link : P.fg;}
                    if rename-tap.has-hover:Rectangle{x:5px;y:25px;width:129px;height:1px;background:P.link;}
                    rename-tap:=TouchArea{enabled:row.mode!="Read only";accessible-role:AccessibleRole.button;accessible-label:"Rename "+row.name;mouse-cursor:text;clicked=>{root.draft-name=row.name;root.name-y=name-box.absolute-position.y;root.naming=i;field.focus();field.select-all();}}
                }
            }
        }
        Rectangle{x:22px;y:469px;width:370px;height:1px;background:P.line;}
        in property <bool> observing;
        in-out property <int> pending:-1;
        if pending>=0:Rectangle{x:22px;y:470px;width:370px;height:46px;
            T{x:0px;y:2px;width:178px;height:21px;text:root.rows[root.pending].name;font-size:14px;font-weight:600;}
            T{x:0px;y:22px;width:185px;height:21px;text:"Manual  "+root.rows[root.pending].level+" → "+root.speed+"%";color:P.muted;font-size:13px;}
            Button{x:185px;width:85px;height:34px;label:"Cancel";hit=>{root.dismiss();}}
            Button{x:278px;width:92px;height:34px;label:"Apply";active:true;hit=>{root.pending=-1;root.panel=1;root.request-apply();}}
        }
        if pending<0:Rectangle{x:22px;y:470px;width:370px;height:40px;
            if root.demo || root.connected:Rectangle{x:0px;width:186px;height:34px;border-radius:8px;background:open-profiles.pressed ? P.dim : open-profiles.has-hover ? P.track : P.surface;
                Path{x:11px;width:16px;height:16px;viewbox-width:20;viewbox-height:20;stroke:P.fg;stroke-width:1.5px;fill:transparent;commands:"M2 5 H8 L10 7 H18 V17 H2 Z M5 2 H10 L12 4 H17";}
                T{x:34px;width:parent.width - 42px;text:root.applied-name=="" ? "Profiles" : "Profiles · "+root.applied-name;font-weight:600;}
                open-profiles:=TouchArea{accessible-role:AccessibleRole.button;accessible-label:"Profiles";mouse-cursor:pointer;clicked=>{root.manage-demo=false;root.plan(0,0);}}
            }
            if root.demo || root.connected:Rectangle{x:222px;width:148px;height:34px;border-radius:7px;background:reset.has-hover ? P.surface : transparent;
                Path{x:9px;width:16px;height:16px;viewbox-width:20;viewbox-height:20;stroke:P.muted;stroke-width:1.6px;fill:transparent;commands:"M3 3 V8 H8 M3 8 A7 7 0 1 1 4 14";}
                T{x:31px;width:117px;text:"Reset all fans";color:reset.has-hover ? P.link : P.muted;font-weight:600;}
                reset:=TouchArea{mouse-cursor:pointer;clicked=>{root.panel=8;}}
            }
        }
        property <length> name-y;
        function finish-name(){
            if naming>=0 {rename(naming,draft-name);naming=-1;keys.focus();}
        }
        if naming>=0:TouchArea{clicked=>{root.finish-name();}}
        Rectangle{visible:root.naming>=0;x:17px;y:root.name-y;width:139px;height:29px;border-radius:6px;background:P.bg;border-width:1px;border-color:P.accent;
            field:=TextInput{x:5px;width:129px;height:29px;vertical-alignment:center;color:P.fg;font-size:14px;font-weight:600;single-line:true;text<=>root.draft-name;
                accepted=>{root.finish-name();}
                key-pressed(e)=>{if e.text==Key.Escape {root.naming=-1;root.keys-focus();return accept;}return reject;}
            }
        }
        if pinned>=0 && plot>=0:TouchArea{y:46px;height:root.height - 46px;
            pointer-event(e)=>{if e.kind==PointerEventKind.down {root.clear-plot();}}
        }
        if plot>=0:History{
            x:27px;y:46px;label:root.plot==0 ? "CPU" : "GPU";data:root.traces[max(0,root.plot)];
            span:["30s","1m","2m","5m"][root.history];pinned:root.pinned>=0;
            changed over=>{root.over-plot=self.over;}
        }
        if !demo && !failed && rows.length==0:T{y:245px;height:50px;text:"Connecting to sensors…";horizontal-alignment:center;color:P.muted;}
        if panel!=0 && panel!=3 && panel!=9 && panel!=20 && panel!=22:Rectangle {
            background:#10102077;
            
            TouchArea {
                clicked=> {
                    root.dismiss();
                }
            }
        }

        if panel==6:Panel {
            width:374px;height:266px;TouchArea{}
            T{x:22px;y:16px;height:30px;text:"Automatic calibration";font-weight:700;font-size:19px;}
            T{x:22px;y:47px;width:330px;height:24px;color:P.muted;text:root.rows[root.selected].name;}
            if root.stage==-2 && root.blocked=="":Rectangle{
                x:22px;y:78px;width:330px;height:112px;
                T{y:0px;height:60px;width:330px;wrap:word-wrap;text:"Aspa tests speeds from 40% down to 20%, then tries to restore your previous setting.";font-size:15px;}
                T{y:61px;height:46px;width:330px;wrap:word-wrap;color:P.warning;text:"Cancel if the fan stops. This test can’t tell if it will restart at low speed.";}
            }
            if root.stage==-2 && root.blocked!="":Rectangle{
                x:22px;y:81px;width:330px;height:112px;
                T{x:0px;y:0px;height:28px;text:"Before you start";font-size:16px;font-weight:600;}
                T{y:34px;height:79px;width:330px;vertical-alignment:top;wrap:word-wrap;text:root.blocked;font-size:15px;}
            }
            if root.stage>=0 && root.stage<=5:Rectangle{
                x:22px;y:88px;width:330px;height:108px;
                T{y:0px;height:32px;text:root.stage==0 ? "Checking sensors…" : root.trial-duty+"%   ·   "+root.trial-rpm+" rpm";font-size:20px;font-weight:600;}
                Rectangle{y:45px;height:6px;border-radius:3px;background:P.line;
                    Rectangle{x:0px;height:6px;width:parent.width*root.stage/5;background:P.accent;border-radius:3px;}}
                T{y:65px;height:30px;color:P.warning;text:"Cancel if airflow stops.";}
            }
            if root.stage==-1 || root.stage>=6:Rectangle{
                x:22px;y:82px;width:330px;height:110px;
                T{height:28px;y:0px;font-size:16px;font-weight:600;text:root.stage==6 ? "Calibration complete" : root.stage==7 ? "Stopped at unstable speed" : "Calibration stopped";}
                T{height:78px;width:330px;y:30px;wrap:word-wrap;color:P.muted;text:root.result;}
            }
            Rectangle{x:22px;width:330px;height:1px;y:193px;background:P.line;}
            property <bool> review:root.stage==-2 && root.blocked!="" && root.blocker>=0;
            property <bool> ready:root.stage==-2 && root.blocked=="";
            Button{x:parent.ready || parent.review ? 106px : 231px;y:210px;width:121px;height:36px;label:root.stage==-1 || root.stage>=6 ? "Done" : root.stage==-2 && root.blocked!="" ? "Back to fans" : "Cancel";hit=>{root.dismiss();}}
            if self.ready:Button{x:235px;y:210px;width:117px;height:36px;active:true;label:"Start test";hit=>{root.action(30,"");}}
            if self.review:Button{x:235px;y:210px;width:117px;height:36px;active:true;label:"Review fan";hit=>{root.action(33,"");}}
        }
        if panel==7:Panel {
            width:396px;height:210px;TouchArea{}
            T{x:22px;y:18px;height:30px;width:364px;text:root.mode==1 ? "Set this fan to "+root.speed+"%?" : "Allow speeds as low as "+root.points[0]+"%?";font-size:18px;font-weight:600;}
            T{x:22px;y:57px;width:372px;height:73px;wrap:word-wrap;color:P.muted;text:root.rows[root.selected].name+" could stop or fail to restart below 40%. Check RPM and airflow after you apply.";}
            Button{x:182px;y:151px;height:36px;width:96px;label:"Go back";hit=>{root.panel=1;}}
            Button{x:286px;y:151px;height:36px;width:108px;label:"Apply anyway";active:true;hit=>{root.panel=1;root.apply();}}
        }
        if !library && (panel==1 || panel==5):Panel {
            width:396px;
            height:root.panel==5 ? 320px : root.mode==2 ? 498px : root.mode==1 ? 305px : 232px;
            x:9px;
            y:(root.height - self.height)/2;
            TouchArea {}

            T{x:16px;y:15px;height:32px;width:211px;text:root.rows[root.selected].name;font-size:18px;font-weight:600;}
            if root.mode!=2 || root.panel==5:T{x:229px;y:17px;width:151px;height:28px;text:root.planning ? root.plan-title : root.rows[root.selected].rpm+"   ·   "+root.rows[root.selected].level;horizontal-alignment:right;color:P.muted;}
            if root.panel==1 && root.mode==2 && root.graphs:Rectangle{x:274px;y:14px;width:105px;height:34px;border-radius:7px;background:show-history.has-hover ? P.surface : transparent;
                Path{x:8px;width:20px;height:18px;viewbox-width:20;viewbox-height:18;commands:"M1 14 L6 8 L10 11 L18 3";stroke:P.link;stroke-width:1.8px;fill:transparent;}
                T{x:36px;width:65px;text:"History";font-weight:600;color:P.link;}
                show-history:=TouchArea{mouse-cursor:pointer;clicked=>{root.compare();}}
            }
            if root.panel==5:Rectangle{
                x:12px;y:62px;width:372px;height:202px;
                for label[i] in ["Temperature","GPU load  ·  Power","Controlled by","Driver range"]:Rectangle{
                    y:i*37px;height:37px;
                    T{x:0px;text:label;color:P.muted;}
                    T{x:154px;width:218px;horizontal-alignment:right;text:i==0 ? root.traces[1].value : i==1 ? (root.activity=="" ? "Unavailable" : root.activity) : i==2 ? "NVIDIA driver" : root.gpu-range;}
                    Rectangle{height:1px;y:36px;background:P.line;}
                }
                T{x:0px;y:157px;height:25px;font-size:13px;color:P.muted;text:"Aspa can read this fan’s speed but can’t change it.";}
                Button{x:272px;y:202px;width:100px;height:36px;label:"Done";hit=>{root.dismiss();}}
            }
            if root.panel==1:Rectangle{
                x:12px;y:62px;width:372px;height:parent.height - 82px;
                Tabs{x:0px;y:0px;width:372px;height:35px;items:["System","Manual","Curve"];index:root.mode;select(i)=>{root.mode=i;}}
                if root.mode==0:T{x:0px;y:45px;height:61px;text:root.demo ? "Simulate automatic fan control." : "Your motherboard controls this fan.";color:P.muted;horizontal-alignment:center;}
                if root.mode==1:Rectangle{
                    x:0px;y:53px;width:372px;height:118px;
                    T{x:0px;y:0px;height:34px;text:"Target speed";font-size:15px;font-weight:600;}
                    Rectangle{
                        x:244px;y:0px;width:128px;height:34px;background:P.surface;border-radius:9px;
                        border-width:1px;border-color:entry.has-focus ? P.muted : P.line;
                        for op[i] in ["−","+"]:Rectangle{
                            x:i*94px;width:34px;height:34px;
                            T{text:op;horizontal-alignment:center;font-size:18px;color:step.has-hover ? P.link : P.muted;}
                            step:=TouchArea{mouse-cursor:pointer;clicked=>{root.speed=clamp(root.speed+(i==0 ? -1 : 1),root.minimum,100);entry.text=root.speed;}}
                        }
                        entry:=TextInput{x:34px;y:0px;width:38px;height:34px;vertical-alignment:center;horizontal-alignment:right;single-line:true;
                            color:root.speed<root.minimum || root.speed>100 ? P.warning : P.fg;font-size:16px;font-weight:600;input-type:number;text:root.speed;
                            edited=>{root.speed=self.text.is-float() ? round(self.text.to-float()) : -1;}
                            accepted=>{if(root.speed>=root.minimum && root.speed<=100){root.request-apply();}}
                        }
                        T{x:74px;width:18px;text:"%";color:P.muted;}
                    }
                    Rectangle{
                        x:0px;y:40px;width:372px;height:32px;
                        
                        Meter{x:0px;width:372px;height:19px;direct:track.pressed;manual:true;amount:root.speed;}
                        track:=TouchArea{mouse-cursor:pointer;
                            function set-value(){root.speed=clamp(round(100*self.mouse-x/self.width),root.minimum,100);entry.text=root.speed;}
                            pointer-event(e)=>{if(e.kind==PointerEventKind.down && e.button==PointerEventButton.left){self.set-value();}}
                            moved=>{if(self.pressed){self.set-value();}}
                        }
                    }
                    T{x:0px;y:71px;height:18px;text:"Min "+root.minimum+"%";color:P.muted;font-size:13px;}
                    T{x:310px;width:62px;y:71px;height:18px;text:"100%";horizontal-alignment:right;color:P.muted;font-size:13px;}
                    T{x:0px;y:92px;height:23px;width:372px;color:root.speed<root.minimum || root.speed>100 || (root.case-fan && root.speed<=40) ? P.warning : P.muted;font-size:13px;
                        text:root.speed<root.minimum || root.speed>100 ? "Enter a speed from "+root.minimum+"% to 100%." : root.case-fan && root.speed<=40 ? "At low speeds, check that the fan keeps spinning." :
                        root.minimum==60 ? "CPU protection can raise this speed." : root.case-fan ? "Keep the fan above its minimum stable speed." : "Drag the bar or type a percentage.";}
                }
                if root.mode==2:Rectangle{
                    x:0px;y:45px;width:372px;height:319px;
                    T{x:4px;y:0px;width:176px;height:22px;text:"Temperature source";color:P.muted;font-size:13px;}
                    T{x:196px;y:0px;width:176px;height:22px;text:"Curve shape";color:P.muted;font-size:13px;}
                    if root.minimum==60:T{x:4px;y:26px;height:32px;width:175px;text:"CPU only";font-weight:600;}
                    if root.minimum!=60:Tabs{x:0px;y:26px;width:178px;height:32px;items:["CPU","GPU"];index:root.sensor;select(i)=>{root.sensor=i;}}
                    Tabs{x:192px;y:26px;width:180px;height:32px;items:["Linear","Smooth"];index:root.curved ? 1 : 0;select(i)=>{root.curved=i==1;}}
                    chart:=Rectangle{
                        x:49px;y:82px;width:300px;height:150px;
                        property <int> degrees:root.traces[root.sensor].degrees;
                        property <int> floor-pct:root.minimum==60 ? 50 : root.minimum>=40 ? 40 : 0;
                        property <float> scale:150/(100 - self.floor-pct);
                        property <string> curve-data:root.curve-path(root.points[0],root.points[1],root.points[2],root.points[3],root.curved,self.floor-pct);
                        property <int> desired:root.curve-speed(root.points[0],root.points[1],root.points[2],root.points[3],root.curved,self.degrees);
                        for i in 5:Rectangle{x:0px;y:i*37.5px;height:1px;background:P.line;
                            T{x:-49px;width:39px;y:-10px;height:20px;font-size:12px;text:round(100 - i*(100 - chart.floor-pct)/4)+"%";color:P.muted;horizontal-alignment:right;}
                        }
                        for i in 4:Rectangle{x:i*100px;width:1px;background:P.line;}
                        Path{x:0px;y:0px;width:300px;height:150px;viewbox-width:300;viewbox-height:150;
                            commands:chart.curve-data+" L300 150 L0 150 Z";fill:@linear-gradient(180deg,P.accent.with-alpha(0.21),P.accent.with-alpha(0.015));}
                        Path{x:0px;y:0px;width:300px;height:150px;viewbox-width:300;viewbox-height:150;
                            stroke:P.accent;stroke-width:2.5px;fill:transparent;commands:chart.curve-data;}
                        if root.current>=chart.floor-pct:Rectangle{
                            y:(100 - root.current)*chart.scale*1px;height:1px;
                            animate y{duration:240ms;easing:ease-out;}
                            for dash[i] in 38:Rectangle{x:i*8px;width:4px;height:1px;background:P.muted;}
                        }
                        if chart.degrees>=30 && chart.degrees<=90:Rectangle{
                            x:(chart.degrees - 30)*5px;width:1px;background:P.muted;
                            animate x{duration:240ms;easing:ease-out;}
                            if root.current>=chart.floor-pct:Rectangle{x:-5px;y:(100 - root.current)*chart.scale*1px - 5px;width:11px;height:11px;border-radius:6px;border-width:2px;border-color:P.bg;background:P.fg;
                                animate y{duration:240ms;easing:ease-out;}}
                        }
                        for t[i] in [30,50,70,90]:Rectangle{
                            x:i*100px - 23px;y:0px;width:46px;height:203px;
                            T{x:0px;y:161px;width:46px;height:19px;text:root.fahrenheit ? (t*1.8+32)+"°F" : t+"°C";color:P.muted;horizontal-alignment:center;font-size:13px;}
                            T{x:0px;y:180px;width:46px;height:21px;text:root.points[i]+"%";color:drag.has-hover ? P.link : P.fg;horizontal-alignment:center;font-size:14px;font-weight:600;}
                            Rectangle{x:16px;y:(100 - root.points[i])*chart.scale*1px - 7px;width:14px;height:14px;border-radius:7px;border-width:3px;border-color:P.accent;background:drag.has-hover || drag.pressed ? P.accent : P.bg;}
                            drag:=TouchArea{x:0px;y:-12px;width:46px;height:174px;mouse-cursor:ns-resize;
                                function update(){root.adjust(i,round(100 - (self.mouse-y - 12px)/1px/chart.scale));}
                                pointer-event(e)=>{if(e.kind==PointerEventKind.down && e.button==PointerEventButton.left){self.update();}}
                                moved=>{if(self.pressed){self.update();}}
                            }
                        }
                    }
                    Rectangle{x:0px;y:288px;width:372px;height:34px;border-radius:7px;background:P.surface;
                        Rectangle{x:10px;width:7px;height:7px;border-radius:4px;background:P.fg;}
                        T{x:23px;width:88px;text:(root.sensor==0 ? "CPU " : "GPU ")+root.traces[root.sensor].value;font-weight:600;font-size:13px;}
                        T{x:110px;width:93px;text:root.rows[root.selected].rpm;font-size:13px;font-weight:600;}
                        T{x:201px;width:50px;text:root.rows[root.selected].level;font-weight:600;}
                        T{x:251px;width:110px;horizontal-alignment:right;color:P.link;font-weight:600;text:"Curve  "+(chart.degrees<0 ? "—" : chart.desired+"%");}
                    }
                }
                Rectangle{y:parent.height - 48px;height:1px;background:P.line;}
                if root.case-fan && !root.planning:Link{x:4px;y:parent.height - 36px;width:100px;height:36px;label:"Calibrate";hit=>{root.action(29,"");}}
                if root.planning || !root.case-fan:Link{x:4px;y:parent.height - 36px;width:98px;height:36px;label:"Presets";hit=>{root.saved-action(0,0);}}
                Button{x:184px;y:parent.height - 36px;width:86px;height:36px;label:"Cancel";hit=>{root.dismiss();}}
                Button{x:278px;y:parent.height - 36px;width:94px;height:36px;label:root.planning ? "Done" : "Apply";enabled:root.mode!=1 || (root.speed>=root.minimum && root.speed<=100);active:true;hit=>{root.request-apply();}}
            }
        }

        property <bool> manage-demo;
        if panel==2:Panel {
            width:370px;
            height:442px;
            TouchArea {
            }
            T {
                x:20px;
                y:14px;
                height:30px;
                font-size:18px;
                font-weight:600;
                text:"Demo profiles";
            }
            Button {
                x:263px;
                y:13px;
                width:88px;
                label:"Done";
                hit=> {
                    root.dismiss();
                }
            }
            Flickable {
                x:18px;
                y:59px;
                width:334px;
                height:179px;
                content-height:max(self.height,root.profiles.length*36px);
                for name[i] in root.profiles:Button {
                    x:0px;
                    y:i*36px;
                    width:330px;
                    label:name + (i==root.startup ? "   ☆" : "");
                    active:i==root.active;
                    hit=> {
                        root.choose(i);
                    }
                }
            }
            if !root.manage-demo:Rectangle{x:18px;y:256px;width:334px;height:168px;
                Button{x:0px;width:102px;y:0px;label:"New";hit=>{root.action(0,"");}}
                Button{x:110px;width:108px;y:0px;label:"Duplicate";hit=>{root.action(1,"");}}
                Button{x:226px;width:108px;y:0px;label:"Manage";hit=>{root.manage-demo=true;}}
                T{y:39px;width:334px;height:61px;wrap:word-wrap;text:root.message!="" ? root.message : root.dirty ? "Save or discard changes before switching profiles." : "☆  Startup profile";color:P.muted;}
                if root.dirty:Button{x:89px;y:116px;width:108px;label:"Discard";hit=>{root.action(7,"");}}
                if root.dirty:Button{x:205px;y:116px;width:129px;label:root.active<4 ? "Save as new" : "Save";active:true;hit=>{root.action(9,"");}}
                if !root.dirty:Button{x:0px;y:112px;width:334px;label:"Set as startup profile";enabled:root.startup!=root.active || root.options[10]!="On";hit=>{root.action(6,"");}}
            }
            if root.manage-demo:Rectangle{x:18px;y:256px;width:334px;height:167px;
                for title[i] in ["Rename","Delete","Import","Export"]:Button{x:mod(i,2)*171px;y:floor(i/2)*40px;width:163px;label:title;enabled:i>=2 || root.active>=4;hit=>{root.action(i+2,"");}}
                T{y:77px;height:46px;width:334px;color:P.muted;font-size:13px;wrap:word-wrap;text:root.message!="" ? root.message : root.active<4 ? "Duplicate a built-in profile to rename or edit it." : "";}
                Button{x:0px;y:128px;width:334px;label:"Back to profiles";hit=>{root.manage-demo=false;}}
            }
        }

        if panel==4:Panel {
            width:334px;
            height:170px;
            TouchArea {
            }
            T {
                x:19px;
                y:15px;
                height:26px;
                font-weight:600;
                font-size:16px;
                text:root.operation==3 ? "Delete preset?" : "Profile name";
            }
            Rectangle {
                x:19px;
                y:54px;
                width:296px;
                height:36px;
                background:P.surface;
                border-radius:7px;
                TextInput {
                    x:8px;
                    width:280px;
                    single-line:true;
                    color:P.fg;
                    font-size:15px;
                    text<=>root.draft-name;
                    read-only:root.operation==3;
                    accepted=> {
                        root.action(root.operation+10,self.text);
                    }
                }
            }
            Button {
                x:18px;
                y:112px;
                width:140px;
                label:"Cancel";
                hit=> {
                    root.panel=2;
                }
            }
            Button {
                x:172px;
                y:112px;
                width:140px;
                label:root.operation==3 ? "Delete" : "Save";
                active:true;
                hit=> {
                    root.action(root.operation+10,root.draft-name);
                }
            }
        }

        if panel==8:Panel{width:360px;height:168px;TouchArea{}
            T{x:20px;y:12px;height:36px;text:"Return all fans to System?";font-weight:600;font-size:17px;}
            T{x:20px;y:49px;width:320px;height:50px;wrap:word-wrap;text:root.demo ? "This changes the simulated profile only." : "The motherboard will control the CPU and case fans. NVIDIA keeps control of GPU fans.";}
            Button{x:124px;y:115px;width:100px;label:"Cancel";hit=>{root.dismiss();}}
            Button{x:232px;y:115px;width:108px;active:true;label:"Restore";hit=>{root.action(32,"");}}
        }
        if panel==3:Rectangle {
            background:P.bg;TouchArea{}
            Back{x:12px;y:8px;height:40px;width:40px;hit=>{root.dismiss();}}
            T{x:60px;y:10px;height:36px;text:"Settings";font-size:19px;letter-spacing:-0.3px;font-weight:700;}
            if root.needs-attention:Rectangle{x:192px;y:12px;width:126px;height:32px;border-radius:8px;background:P.warning.with-alpha(alert-tap.has-hover ? 0.16 : 0.09);
                Path{x:13px;width:16px;height:16px;viewbox-width:20;viewbox-height:20;commands:"M10 2 L19 18 H1 Z M10 7 V12 M10 14 V16";stroke:P.warning;stroke-width:1.5px;fill:transparent;}
                T{x:36px;width:90px;color:P.warning;text:"View alerts";font-weight:600;}
                alert-tap:=TouchArea{mouse-cursor:pointer;accessible-role:AccessibleRole.button;accessible-label:"View alerts";clicked=>{root.panel=22;}}
            }
            Tabs{x:22px;y:55px;width:370px;height:36px;items:["General","Monitoring","Hardware"];index:root.page;select(v)=>{root.page=v;}}
            if root.page==0:Rectangle{
                x:22px;y:96px;width:370px;height:412px;
                SectionTitle{y:6px;text:"Display";}
                Setting{y:36px;height:45px;label:"Theme";Tabs{x:212px;width:158px;height:32px;items:["Azure","Iris"];index:root.iris ? 1 : 0;select(v)=>{root.option(13,v);}}}
                Setting{y:81px;height:45px;label:"Temperature unit";Tabs{x:212px;width:158px;height:32px;items:["°C","°F"];index:root.fahrenheit ? 1 : 0;select(v)=>{if (v==1)!=root.fahrenheit {root.option(1,0);}}}}
                SectionTitle{y:137px;text:"Startup and tray";}
                for title[i] in ["Launch with Windows","Start minimized","Minimize to tray","Close to tray"]:Setting{
                    y:168px + i*44px;height:44px;label:title;toggle:true;value:root.options[i+2];hit=>{root.option(i+2,0);}
                    help:i>=2;explain=>{root.tip=i==2 ? "Minimize hides the window near the Windows clock. Click the Aspa icon to bring it back." : "Closing the window keeps fan control running. Right-click Aspa near the clock and select Quit to stop.";}
                }
                for title[i] in ["Updates","About"]:Rectangle{x:i*190px;y:360px;width:180px;height:42px;border-radius:8px;background:go.has-hover ? P.track : P.surface;
                    T{x:14px;width:134px;text:title;font-weight:600;}
                    if i==0 && root.update-available:Rectangle{x:82px;width:7px;height:7px;border-radius:4px;background:P.link;}
                    Path{x:157px;width:8px;height:14px;viewbox-width:8;viewbox-height:14;commands:"M1 1 L7 7 L1 13";stroke:P.muted;stroke-width:1.5px;fill:transparent;}
                    go:=TouchArea{mouse-cursor:pointer;accessible-role:AccessibleRole.button;accessible-label:title;clicked=>{root.panel=i==0 ? 20 : 9;}}
                }
            }
            if root.page==1:Rectangle{
                x:22px;y:96px;width:370px;height:410px;
                SectionTitle{y:6px;text:"Sensor readings";}
                Setting{y:38px;height:54px;label:"Refresh every";help:true;explain=>{root.tip="Choose how often the numbers and graphs refresh. For example, 2s updates them every two seconds. Fan control runs separately.";}
                    Tabs{x:178px;width:192px;height:34px;items:["0.5s","1s","2s","5s"];index:root.interval;select(v)=>{root.option(6,v);}}}
                Setting{y:92px;height:54px;label:"Slow refresh when hidden";help:true;explain=>{root.tip="When Aspa is hidden or minimized, readings refresh every 5 seconds. Fan control keeps running at its usual rate.";};value:root.options[9];toggle:true;hit=>{root.option(9,0);}}
                SectionTitle{y:166px;text:"Temperature graphs";}
                Setting{y:198px;height:54px;label:"Show graphs";
                    Tabs{x:178px;width:192px;height:34px;items:["Hover","Click","Off"];index:!root.graphs ? 2 : root.click-graphs ? 1 : 0;select(v)=>{root.option(8,v);}}}
                Setting{y:252px;height:54px;label:"Time range";opacity:root.graphs ? 1 : 0.5;
                    Tabs{x:178px;width:192px;height:34px;items:["30s","1m","2m","5m"];index:root.history;select(v)=>{if root.graphs {root.option(7,v);}}}}
                T{x:0px;y:320px;width:370px;height:64px;color:P.muted;wrap:word-wrap;text:!root.graphs ? "Temperatures and fan control stay active while graphs are off." : root.click-graphs ? "Click CPU or GPU to see its graph. Click again or press Esc to close it." : "Hover over CPU or GPU to see its graph. Click to keep it open. Press Esc to close it.";}
            }
            if root.page==2:Rectangle{
                x:22px;y:96px;width:370px;height:410px;
                SectionTitle{y:6px;text:"Devices";}
                Setting{y:38px;label:"Motherboard";value:root.demo ? "Simulation" : root.connected ? "MSI · NCT6687D" : root.failed ? "" : root.observing ? "Read only" : "Connecting…";
                    if !root.demo && root.failed:Button{x:258px;width:112px;label:"Reconnect";hit=>{root.action(20,"");}}}
                Setting{y:86px;label:"GPU fans";value:root.demo ? "Simulation" : "Read only";}
                if !root.demo && root.observing:Rectangle{y:148px;height:264px;
                    SectionTitle{y:0px;text:"Read-only monitoring";}
                    T{y:42px;width:366px;height:104px;vertical-alignment:top;wrap:word-wrap;text:root.issue=="" ? "Checking for shared fan speeds…" : root.issue;}
                    T{y:155px;width:366px;height:96px;color:P.muted;vertical-alignment:top;wrap:word-wrap;text:"Aspa only adjusts fan speeds on validated boards. Other devices can report RPM without granting control.";}
                }
                if !root.demo && !root.observing:Rectangle{y:148px;height:264px;
                    SectionTitle{y:0px;text:"CPU fan safety";}
                    T{x:0px;y:32px;height:26px;font-weight:600;text:"Minimum";}
                    T{x:100px;y:32px;width:270px;height:26px;text:"60% or the starting speed, if higher";horizontal-alignment:right;color:P.muted;}
                    T{x:0px;y:65px;height:26px;font-weight:600;text:root.fahrenheit ? "At 158°F" : "At 70°C";}
                    T{x:102px;y:65px;width:268px;height:26px;text:"Fan runs at full speed";horizontal-alignment:right;color:P.muted;}
                    T{x:0px;y:98px;height:26px;font-weight:600;text:root.fahrenheit ? "At 167°F" : "At 75°C";}
                    T{x:98px;y:98px;width:272px;height:26px;text:"Motherboard takes over";horizontal-alignment:right;color:P.muted;}
                    SectionTitle{y:142px;text:"Sensor connection";}
                    Setting{y:173px;height:42px;label:"Delays this session";value:""+root.delay-count;}
                    T{x:0px;y:219px;width:370px;height:40px;text:root.needs-attention ? "Open View alerts above for details." : root.connected ? "Motherboard readings are available." : "Waiting for the motherboard.";font-size:13px;color:P.muted;}
                }
                SectionTitle{y:151px;visible:root.demo;text:"Simulation";}
                if root.demo:Rectangle{y:187px;height:210px;
                    for title[i] in ["Use startup profile","Temperature smoothing","Hysteresis"]:Setting{
                        y:i*50px;height:50px;label:title;value:root.options[10+i];toggle:true;hit=>{root.option(i+10,0);}help:true;
                        explain=>{root.tip=i==0 ? "Load the starred profile when starting a demo. Mark a profile with Set default." : i==1 ? "In the demo, a falling temperature moves halfway toward the new reading on each update. Rises take effect immediately." : root.fahrenheit ? "In the demo, a drop of 1.8°F after smoothing is ignored. A drop of 3.6°F counts. Rises are immediate." : "In the demo, a drop of 1°C after smoothing is ignored. A drop of 2°C counts. Rises are immediate.";}
                    }
                }
            }
        }
        if panel==9 || panel==20 || panel==22:Rectangle{
            background:P.bg;TouchArea{}
            Back{x:12px;y:8px;height:40px;width:40px;hit=>{root.panel=3;}}
            T{x:60px;y:10px;height:36px;text:root.panel==9 ? "About" : root.panel==20 ? "Updates" : "Sensor alerts";font-size:19px;font-weight:700;}
            Rectangle{y:56px;height:1px;background:P.line;}
            if root.panel==22:Rectangle{x:22px;y:76px;width:370px;height:420px;
                SectionTitle{y:0px;text:root.needs-attention ? root.failed ? "Connection unavailable" : root.delay-active ? "Checking sensor readings" : "Fan control needs attention" : "Readings restored";color:root.needs-attention ? P.warning : P.link;}
                T{x:0px;y:37px;width:370px;height:88px;vertical-alignment:top;wrap:word-wrap;text:!root.needs-attention ? "The delay has cleared. Check fan speeds on the main screen." : root.delay-active ? "The motherboard took too long to respond. Aspa is checking four fresh readings before resuming eligible settings." : root.failed ? "Check the connection before retrying. Keep only one fan controller open." : "Check fan speeds and resolve the cause below before applying your settings again.";}
                Rectangle{x:0px;y:134px;width:370px;height:157px;background:P.surface;border-radius:10px;
                    T{x:15px;y:12px;width:340px;height:24px;font-weight:600;text:"Details";}
                    T{x:15px;y:40px;width:340px;height:104px;wrap:word-wrap;vertical-alignment:top;color:P.muted;text:!root.needs-attention ? "No active alerts." : root.issue=="" ? "No sensor data available." : root.issue;}
                }
                Setting{y:300px;label:"Delays this session";value:""+root.delay-count;}
                Button{x:0px;y:373px;width:370px;height:40px;active:true;label:root.failed ? "Reconnect" : "Back to settings";hit=>{if root.failed {root.action(20,"");root.page=2;}root.panel=3;}}
            }
            if root.panel==20:Rectangle{x:22px;y:76px;width:370px;height:420px;
                SectionTitle{y:0px;text:"GitHub Releases";}
                Setting{y:34px;label:"Installed version";value:"Aspa "+root.version;}
                Setting{y:82px;label:"Release channel";value:"Stable";}
                Setting{y:130px;label:"Check automatically";toggle:true;value:root.auto-updates ? "On" : "Off";hit=>{root.option(14,0);}}
                T{x:0px;y:186px;width:370px;height:50px;wrap:word-wrap;color:P.muted;vertical-alignment:top;text:root.auto-updates ? "Aspa checks once a day while running. You choose when to install a release." : "Check for updates whenever you choose. Aspa won’t install anything automatically.";}
                Rectangle{x:0px;y:250px;width:370px;height:97px;background:P.surface;border-radius:10px;
                    T{x:15px;y:10px;width:340px;height:25px;text:root.checking ? "Checking GitHub…" : root.update-available ? "Update available" : "Release status";color:root.update-available ? P.link : P.fg;font-weight:600;}
                    T{x:15px;y:38px;width:340px;height:47px;vertical-alignment:top;wrap:word-wrap;color:P.muted;text:root.checking ? "Looking for stable versions of Aspa." : root.update-status;}
                }
                Button{x:0px;y:372px;width:176px;height:40px;active:!root.update-available;label:root.checking ? "Checking…" : "Check now";enabled:!root.checking;hit=>{root.check-updates();}}
                Button{x:186px;y:372px;width:184px;height:40px;active:root.update-available;label:root.update-available ? "View update" : "View releases";hit=>{root.releases();}}
            }
            if root.panel==9:Rectangle{x:22px;y:77px;width:370px;height:420px;
                Image{y:20px;width:62px;height:62px;source:root.mark;colorize:P.accent;}
                T{y:93px;height:38px;text:"Aspa";font-size:27px;font-weight:700;horizontal-alignment:center;}
                T{y:135px;height:25px;text:"Fan control for Windows";horizontal-alignment:center;color:P.muted;}
                T{y:168px;height:24px;text:"Created by dist6";font-weight:600;horizontal-alignment:center;}
                Setting{y:225px;label:"Version";value:root.version;}
                Setting{y:273px;label:"Platform";value:"Windows x64";}
                Button{x:0px;y:332px;width:370px;height:38px;label:root.update-available ? "View available update" : "Updates";hit=>{root.panel=20;}}
                Button{y:379px;width:370px;height:36px;enabled:false;label:"☕  Buy me a coffee";}
            }
        }
        if panel==15:Panel{width:378px;height:root.plan-names.length<=3 ? 362px : 412px;TouchArea{}
            T{x:20px;y:14px;height:30px;text:"Fan profiles";font-weight:700;font-size:19px;}
            T{x:20px;y:49px;width:338px;height:40px;wrap:word-wrap;color:P.muted;text:"Choose a profile to review all fan settings before applying.";}
            Flickable{x:20px;y:99px;width:338px;height:parent.height - 170px;content-height:max(self.height,root.plan-names.length*64px);interactive:self.content-height>self.height;
                for title[i] in root.plan-names:Rectangle{x:0px;y:i*64px;width:338px;height:62px;border-radius:8px;background:pick.has-hover ? P.surface : transparent;
                    T{x:8px;y:5px;width:285px;height:25px;font-weight:600;font-size:16px;text:title;color:root.applied-name==title ? P.link : P.fg;}
                    T{x:8px;y:30px;width:295px;height:23px;color:P.muted;text:i==0 ? "Lower speeds at light loads" : i==1 ? "Everyday cooling" : i==2 ? "More airflow under load" : "Custom profile";}
                    Path{x:314px;width:8px;height:14px;viewbox-width:8;viewbox-height:14;commands:"M1 1 L7 7 L1 13";stroke:P.muted;stroke-width:1.6px;fill:transparent;}
                    Rectangle{y:62px;height:1px;background:P.line;}
                    pick:=TouchArea{mouse-cursor:pointer;clicked=>{root.plan(1,i);}}
                }
            }
            if root.demo:Link{x:20px;y:parent.height - 56px;width:175px;height:36px;label:"Demo tools";hit=>{root.panel=2;}}
            Button{x:255px;y:parent.height - 56px;width:103px;height:36px;label:"Close";hit=>{root.dismiss();}}
        }
        if panel==16:Panel{width:384px;height:213px + root.plan-details.length*53px;TouchArea{}
            Back{x:10px;y:11px;width:36px;height:36px;hit=>{root.dismiss();}}
            T{x:51px;y:12px;width:305px;height:35px;text:root.plan-title+(root.plan-dirty ? "  •" : "");font-weight:700;font-size:19px;}
            T{x:20px;y:53px;width:344px;height:41px;wrap:word-wrap;color:P.muted;text:root.demo ? "Select a fan to edit its simulated settings." : "Select a fan to edit its settings. GPU fans stay under NVIDIA control.";}
            for desc[i] in root.plan-details:Rectangle{x:18px;y:98px + i*53px;width:348px;height:52px;border-radius:7px;background:tap.has-hover ? P.surface : transparent;
                T{x:3px;width:143px;text:root.rows[i].name;font-weight:600;}
                T{x:148px;width:175px;text:desc;font-size:13px;horizontal-alignment:right;color:P.muted;}
                Path{x:335px;width:7px;height:12px;viewbox-width:8;viewbox-height:12;commands:"M1 1 L6 6 L1 11";stroke:P.link;stroke-width:1.6px;fill:transparent;}
                Rectangle{y:52px;height:1px;background:P.line;}
                tap:=TouchArea{mouse-cursor:pointer;clicked=>{root.plan(2,i);}}
            }
            Link{x:20px;y:parent.height - 109px;height:36px;width:150px;label:"Save as new";hit=>{root.plan-name="";root.panel=17;}}
            Link{x:198px;y:parent.height - 109px;height:36px;width:166px;align-end:true;label:root.plan-index<3 ? "Restore defaults" : "Delete profile";hit=>{root.panel=19;}}
            Button{x:20px;y:parent.height - 57px;width:142px;height:36px;label:root.plan-dirty ? "Save only" : "Back";hit=>{if root.plan-dirty {root.plan(4,0);}else{root.dismiss();}}}
            Button{x:171px;y:parent.height - 57px;width:193px;height:36px;active:true;label:root.plan-dirty ? "Save and apply all" : "Apply all";hit=>{root.plan(6,0);}}
        }
        if panel==17 || panel==18 || panel==19 || panel==21:Panel{width:362px;height:206px;TouchArea{}
            T{x:18px;y:15px;width:330px;height:32px;font-weight:700;font-size:17px;text:root.panel==17 ? "Save a new profile" : root.panel==18 ? "Apply low fan speeds?" : root.panel==21 ? "Discard unsaved changes?" : root.plan-index<3 ? "Restore default settings?" : "Delete profile?";}
            if root.panel!=17:T{x:18px;y:52px;width:325px;height:83px;wrap:word-wrap;color:root.panel==18 ? P.warning : P.muted;text:root.panel==18 ? "One or more fans may fall below 40% and stop spinning. Check airflow and RPM after applying." : root.plan-title+"   ·   This won’t change fan speeds.";}
            if root.panel==17:Rectangle{x:18px;y:70px;width:326px;height:40px;border-radius:7px;border-width:1px;border-color:P.dim;
                if root.plan-name=="":T{x:12px;color:P.muted;text:"Profile name";}
                TextInput{x:12px;width:302px;height:40px;vertical-alignment:center;font-size:15px;color:P.fg;single-line:true;text<=>root.plan-name;accepted=>{root.plan(5,0);}}
            }
            Button{x:66px;y:148px;width:116px;height:36px;label:"Cancel";hit=>{root.panel=16;}}
            Button{x:191px;y:148px;width:153px;height:36px;active:true;label:root.panel==17 ? "Save copy" : root.panel==18 ? "Apply anyway" : root.panel==21 ? "Discard" : root.plan-index<3 ? "Restore" : "Delete";hit=>{root.plan(root.panel==17 ? 5 : root.panel==18 ? 7 : root.panel==21 ? 0 : 8,0);}}
        }

        in-out property <bool> library;
        in-out property <string> profile-name;
        in property <[string]> saved-names;
        callback saved-action(int,int);
        property <int> deleting:-1;
        property <bool> managing;
        changed library=>{deleting=-1;managing=false;}
        in property <[string]> saved-details;
        in property <string> profile-feedback;
        if library:Rectangle{TouchArea{clicked=>{root.library=false;}}
            Panel{width:374px;height:242px + 56px*clamp(root.saved-names.length,1,4);TouchArea{}
                T{x:20px;y:13px;height:32px;text:"Fan presets";font-weight:700;font-size:18px;}
                if root.saved-names.length>0:Button{x:256px;y:13px;width:98px;label:root.managing ? "Done" : "Manage";hit=>{root.deleting=-1;root.managing=!root.managing;}}
                T{x:20px;y:49px;height:24px;width:334px;text:root.rows[root.selected].name+"   ·   "+(root.mode==0 ? "System" : root.mode==1 ? "Manual "+root.speed+"%" : (root.sensor==0 ? "CPU" : "GPU")+" curve");color:P.muted;}
                Rectangle{x:20px;y:84px;width:232px;height:36px;border-radius:8px;background:P.surface;border-width:1px;border-color:input.has-focus ? P.accent : P.dim;
                    if root.profile-name=="":T{x:11px;text:"New preset name";color:P.muted;}
                    input:=TextInput{x:11px;width:207px;height:36px;vertical-alignment:center;color:P.fg;font-size:14px;single-line:true;text<=>root.profile-name;accepted=>{root.saved-action(1,0);root.deleting=-1;root.managing=false;}}
                }
                Button{x:260px;y:84px;width:94px;height:36px;active:true;label:"Save";enabled:root.profile-name!="";hit=>{root.saved-action(1,0);root.deleting=-1;root.managing=false;}}
                T{x:20px;y:124px;width:334px;height:44px;color:P.muted;wrap:word-wrap;font-size:13px;text:root.profile-feedback!="" ? root.profile-feedback : root.saved-names.length==0 ? "Save the current settings to reuse them later." : "Load a preset to preview these settings.";}
                if root.saved-names.length==0:T{y:170px;height:56px;text:"No presets saved yet";horizontal-alignment:center;color:P.muted;}
                Flickable{x:20px;y:170px;width:334px;height:parent.height - 242px;content-height:max(self.height,root.saved-names.length*56px);interactive:root.saved-names.length>4;
                    for name[i] in root.saved-names:Rectangle{x:0px;y:i*56px;height:56px;width:334px;
                        Rectangle{y:55px;height:1px;background:P.line;}
                        if root.deleting!=i:Rectangle{
                            T{x:0px;y:4px;width:241px;height:23px;text:name;font-weight:600;font-size:15px;}
                            T{x:0px;y:26px;width:244px;height:22px;text:root.saved-details[i];color:P.muted;font-size:13px;}
                            Button{x:254px;width:80px;label:root.managing ? "Delete" : "Load";hit=>{if root.managing {root.deleting=i;}else{root.saved-action(2,i);}}}
                        }
                        if root.deleting==i:Rectangle{
                            T{x:0px;y:6px;width:160px;height:23px;text:"Delete preset?";font-weight:600;}
                            T{x:0px;y:29px;width:160px;height:22px;text:name;color:P.muted;}
                            Button{x:164px;width:78px;label:"Cancel";hit=>{root.deleting=-1;}}
                            Button{x:249px;width:85px;label:"Delete";hit=>{root.saved-action(3,i);root.deleting=-1;if root.saved-names.length==0 {root.managing=false;}}}
                        }
                    }
                }
                T{x:20px;y:parent.height - 57px;width:130px;height:36px;color:P.muted;text:root.saved-names.length==0 ? "" : root.saved-names.length==1 ? "1 preset" : root.saved-names.length+" presets";}
                Button{x:210px;y:parent.height - 57px;width:144px;height:36px;label:"Back to fan";hit=>{root.library=false;}}
            }
        }
        if comparing:Rectangle{background:P.bg;TouchArea{}
            Back{x:10px;y:10px;width:40px;height:40px;hit=>{root.comparing=false;}}
            T{x:56px;y:10px;width:272px;height:40px;text:root.rows[root.selected].name;font-size:18px;font-weight:600;}
            T{x:324px;y:10px;width:70px;height:40px;color:P.muted;text:"History";horizontal-alignment:right;}
            for i in 2:History{x:27px;y:61px + i*216px;paired:true;pinned:true;
                drop-shadow-blur:0px;drop-shadow-color:transparent;
                label:i==0 ? (root.sensor==0 ? "CPU" : "GPU") : "RPM";
                data:i==0 ? root.traces[root.sensor] : root.rpm-trace;
                span:["30s","1m","2m","5m"][root.history];
                cross:inspect.has-hover ? inspect.mouse-x : -1px;}
            inspect:=TouchArea{x:95px;y:114px;width:274px;height:316px;mouse-cursor:crosshair;}
        }
        if tip!="":Rectangle{background:#10102066;TouchArea{clicked=>{root.tip="";}}
            Panel{width:316px;height:158px;
                T{x:18px;y:9px;width:280px;height:90px;wrap:word-wrap;text:root.tip;font-size:13px;}
                Button{x:200px;y:108px;width:98px;label:"Got it";active:true;hit=>{root.tip="";}}
            }
        }
        if loading!="":Rectangle{background:P.bg;TouchArea{}
            if !root.demo:Link{x:146px;y:348px;width:122px;height:34px;label:"Continue to Aspa";hit=>{root.loading="";}}
            property <float> phase:0;
            init=>{self.phase=1;}
            animate phase {duration:420ms;easing:ease-out;}
            Image{y:185px + (1 - parent.phase)*16px;width:66px;height:66px;source:root.mark;colorize:P.accent;opacity:parent.phase;}
            T{y:272px + (1 - parent.phase)*9px;height:30px;text:root.loading;opacity:parent.phase;color:P.muted;horizontal-alignment:center;}
            Rectangle{y:317px;width:170px;height:3px;background:P.track;
                Rectangle{x:0px;background:P.accent;width:root.loading=="Starting sensor helper…" ? 48px : root.loading=="Connecting to sensors…" ? 110px : 165px;animate width{duration:210ms;easing:ease-out;}}
            }
        }
        callback frame-action(bool);
        callback drag-by(float,float);
        if !library && (panel==0 || panel==3 || panel==9 || panel==20 || panel==22 || loading!="") && tip=="":Rectangle{
            y:0px;height:46px;
            TouchArea{
                x:root.panel!=0 ? 52px : 0px;
                width:root.loading!="" ? 330px : root.panel==3 && root.needs-attention ? 136px : root.panel!=0 ? 278px : 142px;
                pointer-event(event)=>{if event.kind==PointerEventKind.down {root.finish-name();root.clear-plot();}}
                moved=>{if self.pressed {root.drag-by((self.mouse-x - self.pressed-x)/1px,(self.mouse-y - self.pressed-y)/1px);}}
            }
            for i in 2:Rectangle{
                x:333px + i*32px;y:11px;width:31px;height:32px;border-radius:7px;
                background:button.has-hover ? (i==1 ? #c42b1c : P.surface) : transparent;
                animate background{duration:90ms;}
                Path{width:12px;height:12px;viewbox-width:12;viewbox-height:12;
                    commands:i==0 ? "M1 6 H11" : "M1.5 1.5 L10.5 10.5 M10.5 1.5 L1.5 10.5";
                    stroke:i==1 && button.has-hover ? white : P.muted;stroke-width:1.2px;fill:transparent;}
                button:=TouchArea{accessible-role:AccessibleRole.button;accessible-label:i==0 ? "Minimize" : "Close";
                    clicked=>{root.finish-name();root.clear-plot();root.frame-action(i==1);}}
            }
        }
    }
}
