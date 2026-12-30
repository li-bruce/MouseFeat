using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Text;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    // One sheet per action, no code or filesystem references. Never extract an imported archive.
    internal sealed class Clips : IDisposable
    {
        // Keep the original eight timeline indices stable. The native preview
        // and the rig editor use this same order for the optional sequences.
        public static readonly string[] States = { "idle","walk","run","click","drag","roll","dizzy","sleep" };
        public static readonly string[] ChaseStates = { "chase","boost","portal" };
        public static readonly string[] FreeStates = { "look","stretch","groom","play" };
        public static readonly string[] FreeTitles = { "张望","伸懒腰","洗脸","扑玩" };
        public static readonly string[] AllStates = States.Concat(ChaseStates).Concat(FreeStates).ToArray();
        internal static readonly int[] Rates = { 8,16,20,20,12,24,10,6 };
        internal static readonly int[] Counts = { 8,12,8,6,6,12,10,8 };
        internal static readonly string[] Titles = { "待机","移动","冲刺","点击","拖动","滚轮","摇晃","睡觉" };
        sealed class Track
        {
            public Bitmap Sheet;
            public int Count, Rate;
        }
        readonly Dictionary<string,Track> map = new Dictionary<string,Track>();
        int cell, size, facing, lastSign=1, lastEvent;
        double ax,ay, start, lastTime;
        string current;
        public string Name { get; private set; }
        public int Rate(int i) { return map[Resolve(AllStates[i])].Rate; }
        public int Frames(int i) { return map[Resolve(AllStates[i])].Count; }
        public int FrameIndex { get; private set; }
        public string Playing { get {return current;} }
        public int CurrentRate { get {return map[current].Rate;} }
        public string[] Actions { get { return AllStates.Where(map.ContainsKey).ToArray(); } }
        public string Describe(string name)
        {
            Track t;
            if(map.TryGetValue(name,out t)) return t.Count+" 帧   ·   "+t.Rate+" fps";
            if(name=="portal") return "沿用当前动作";
            if(name=="chase" || name=="boost" && !map.ContainsKey("chase")) return "沿用常规步态";
            return "沿用 "+Resolve(name);
        }
        static InvalidDataException Bad(string text) { return new InvalidDataException(text); }
        static IDictionary<string,object> Fields(object value, params string[] allowed)
        {
            var obj = value as IDictionary<string,object>;
            if(obj == null) throw Bad("pet.json 需要 JSON 对象。");
            foreach(string key in obj.Keys)
                if (!allowed.Contains(key)) throw Bad("pet.json 中无法识别字段 " + key);
            return obj;
        }
        static int Integer(IDictionary<string,object> obj,string key,int min,int max,int fallback)
        {
            if (!obj.ContainsKey(key)) return fallback;
            if (!(obj[key] is int) || (int)obj[key] < min || (int)obj[key] > max)
                throw Bad(key + " 应为 " + min + "–" + max + " 之间的整数。");
            return (int)obj[key];
        }
        static double Coord(object o)
        {
            if(!(o is int || o is decimal || o is double)) throw Bad("锚点坐标必须是数字。");
            double n = Convert.ToDouble(o);
            if(!(n>=.1 && n<=.9)) throw Bad("锚点坐标建议使用 0.5，可选范围为 0.1–0.9。");
            return n;
        }
        static byte[] Read(ZipArchiveEntry e,int limit)
        {
            if(e.Length > limit) throw Bad(e.Name + " 超出文件大小限制。");
            using(var reader=new BinaryReader(e.Open()))
            {
                byte[] b=reader.ReadBytes((int)e.Length+1);
                if(b.Length!=e.Length) throw Bad(e.Name + " 文件不完整。");
                return b;
            }
        }
        public static string Check(byte[] zip)
        {
            using(var clips=new Clips(zip)) return clips.Name;
        }
        public Clips(byte[] zip)
        {
            try { Load(zip); }
            catch(InvalidDataException) { Dispose(); throw; }
            catch(Exception ex)
            {
                Dispose();
                throw new InvalidDataException("无法读取动画包。请检查 ZIP、pet.json 和 PNG 是否完整。",ex);
            }
        }

        void Load(byte[] data)
        {
            if(data.Length > 12*1024*1024) throw Bad("ZIP 包上限为 12 MiB。");
            using(var zip=new ZipArchive(new MemoryStream(data,false),ZipArchiveMode.Read))
            {
                // Manifest, one sheet per action and an optional directory entry.
                if(zip.Entries.Count>FrameSlots.Limit+2) throw Bad("最多可放入 48 张动作帧条。");
                var files=new Dictionary<string,ZipArchiveEntry>(StringComparer.OrdinalIgnoreCase);
                var manifest=zip.Entries.FirstOrDefault(e=>e.Name=="pet.json");
                if(manifest==null) throw Bad("缺少 pet.json，请从制作模板开始。");
                string root=manifest.FullName.Substring(0,manifest.FullName.Length-manifest.Name.Length);
                if(root.Contains("..") || root.Contains("\\") || root.StartsWith("/") || root.Contains(":")) throw Bad("压缩包路径无效。");
                foreach(var e in zip.Entries)
                {
                    if(e.FullName==root && e.Name=="") continue;
                    if(e.FullName!=root+e.Name || files.ContainsKey(e.Name) ||
                        (e.Name!="pet.json" && !(e.Name.EndsWith(".png",StringComparison.Ordinal) &&
                        FrameSlots.Valid(e.Name.Substring(0,e.Name.Length-4)))))
                        throw Bad("请仅压缩 pet.json 和同一目录下的动作帧条。无法识别 " + e.Name);
                    files.Add(e.Name,e);
                }
                string json=new UTF8Encoding(false,true).GetString(Read(manifest,16384)).TrimStart('\uFEFF');
                var m=Fields(new JavaScriptSerializer{RecursionLimit=5}.DeserializeObject(json),
                    "version","name","cell","size","anchor","facing","fps","actions","slots");
                if(Integer(m,"version",1,1,0)!=1) throw Bad("请设置 version 为 1。");
                Name=m.ContainsKey("name") ? m["name"] as string : null;
                if(String.IsNullOrWhiteSpace(Name) || Name.Length>32) throw Bad("请填写 1–32 字的 name。");
                cell=Integer(m,"cell",32,512,128);
                size=Integer(m,"size",32,90,58);
                string dir=m.ContainsKey("facing") ? m["facing"] as string : "right";
                if(dir!="right" && dir!="left" && dir!="fixed") throw Bad("facing 应填写 right、left 或 fixed。");
                facing=dir=="fixed"?0:dir=="right"?1:-1;
                ax=ay=.5;
                if(m.ContainsKey("anchor"))
                {
                    var a=m["anchor"] as object[];
                    if(a==null || a.Length!=2) throw Bad("anchor 应为两个数，例如 [0.5, 0.5]。");
                    ax=Coord(a[0]); ay=Coord(a[1]);
                }
                int fps=Integer(m,"fps",1,60,12);
                var sources=files.Keys.Where(k=>k!="pet.json").Select(k=>k.Substring(0,k.Length-4)).ToArray();
                if(sources.Length>FrameSlots.Limit || !sources.Contains("idle"))
                    throw Bad("需要 idle.png，最多可放入 48 张动作帧条。");
                var acts=m.ContainsKey("actions") ? Fields(m["actions"],AllStates.Concat(sources).ToArray()) : new Dictionary<string,object>();
                var slots=m.ContainsKey("slots") ? Fields(m["slots"],AllStates) : new Dictionary<string,object>();
                foreach(var pair in slots)
                    if(!sources.Contains(pair.Value as string))throw Bad(pair.Key+" 指向的动作帧条不存在。");
                long total=0;
                foreach(string state in AllStates.Union(sources))
                {
                    if(!AllStates.Contains(state) && !acts.ContainsKey(state))
                        throw Bad("请在 actions 中声明自定义片段 "+state);
                    var def=acts.ContainsKey(state)?Fields(acts[state],"fps"):new Dictionary<string,object>();
                    int rate=Integer(def,"fps",1,60,fps);
                    if(!sources.Contains(state))continue;
                    byte[] png=Read(files[state+".png"],6*1024*1024);
                    if(png.Length<33) throw Bad(state+".png 不完整。");
                    int w=System.Net.IPAddress.NetworkToHostOrder(BitConverter.ToInt32(png,16));
                    if(w<cell || w%cell!=0 || w/cell>32 || w>8192)
                        throw Bad(state+".png 应为 1–32 格横排，宽度应是 "+cell+" 的倍数，最多 8192 像素。");
                    total+=(long)w*cell;
                    if(total>16777216) throw Bad("所有动作合计最多 16 兆像素，请缩小画布或减少帧数。");
                    try
                    {
                        var clip=new Track{Sheet=Sticker.Sheet(png,w,cell),Count=w/cell,Rate=rate};
                        // Keep a single image for all users of this strip.
                        // Unbound source art remains only in the original ZIP.
                        bool retained=false;
                        try {
                            CheckCells(clip);
                            foreach(string slot in AllStates){
                                string source=slots.ContainsKey(slot)?(string)slots[slot]:slot;
                                if(source!=state)continue;
                                map.Add(slot,clip);
                                retained=true;
                            }
                        }
                        finally {if(!retained)clip.Sheet.Dispose();}
                    }
                    catch(InvalidDataException ex) { throw Bad(state+".png  "+ex.Message); }
                }
            }
        }

        void CheckCells(Track track)
        {
            Bitmap b=track.Sheet;
            var pixels=b.LockBits(new Rectangle(0,0,b.Width,b.Height),ImageLockMode.ReadOnly,PixelFormat.Format32bppPArgb);
            try
            {
                byte[] row=new byte[b.Width*4];
                bool[] clear=new bool[track.Count], filled=new bool[track.Count];
                for(int y=0;y<cell;y++)
                {
                    System.Runtime.InteropServices.Marshal.Copy(IntPtr.Add(pixels.Scan0,pixels.Stride*y),row,0,row.Length);
                    for(int i=0;i<track.Count;i++)
                    {
                        if(clear[i] && filled[i]) continue;
                        for(int x=i*cell*4+3;x<(i+1)*cell*4;x+=4)
                        {
                            if(row[x]==0) clear[i]=true;
                            if(row[x]>0) filled[i]=true;
                        }
                    }
                }
                for(int i=0;i<track.Count;i++)
                    if(!clear[i] || !filled[i]) throw Bad("第 "+(i+1)+" 帧"+(!clear[i]?"没有透明背景。":"是空白帧。"));
            }
            finally { b.UnlockBits(pixels); }
        }

        string Resolve(string key)
        {
            if(map.ContainsKey(key)) return key;
            if(key=="boost" && map.ContainsKey("chase")) return "chase";
            if(key=="boost" || key=="chase") return Resolve("run");
            if((key=="run" || key=="drag") && map.ContainsKey("walk")) return "walk";
            return "idle";
        }

        public void Draw(Graphics g,Pose p)
        {
            string state = p.Override;
            bool restart = p.Time < lastTime || p.Event!=lastEvent && p.Cue!=null;
            lastTime = p.Time;
            if(state==null)
            {
                bool sprint=p.Speed>(current=="run" ? 160 : 210);
                state=p.Nap>.36?"sleep":p.Grip>.24?"drag":sprint?"run":p.Run>.18?"walk":"idle";
                // Event edges, not the length of the procedural gesture, drive authored one-shots.
                if(p.Cue!=null) state=p.Cue;
                else if(!restart && (current=="click" || current=="roll" || current=="dizzy") &&
                    state!="drag" && (state!="sleep" || p.Nap<.95))
                {
                    Track one=map[current];
                    if((p.Time-start)*one.Rate+1e-7<one.Count) state=current;
                }
            }
            string next=Resolve(state);
            if(next!=current || restart) {
                double offset=0;
                if(!restart && p.Cue==null && p.Override==null &&
                   ((current=="walk" && next=="run") || (current=="run" && next=="walk"))) {
                    var from=map[current]; var to=map[next];
                    double phase=((p.Time-start)*from.Rate/from.Count)%1.0;
                    offset=phase*to.Count/to.Rate;
                }
                start=p.Time-offset; current=next;
            }
            lastEvent=p.Event;
            var clip=map[current];
            double elapsed=p.Override==null ? p.Time-start : p.Time;
            int frame=(int)(Math.Max(0,elapsed)*clip.Rate+1e-7);
            int index=FrameIndex=current=="portal"?Math.Min(frame,clip.Count-1):frame%clip.Count;
            double dx=Math.Cos(p.Face);
            if(Math.Abs(dx)>.14) lastSign=Math.Sign(dx);
            if(facing!=0 && facing!=lastSign) g.ScaleTransform(-1,1);
            float extent=size;
            g.InterpolationMode = InterpolationMode.HighQualityBilinear;
            g.DrawImage(clip.Sheet,new RectangleF((float)(-ax*extent),(float)(-ay*extent),extent,extent),
                new RectangleF(index*cell,0,cell,cell),GraphicsUnit.Pixel);
        }
        public void Dispose() { foreach(var clip in map.Values.Distinct()) clip.Sheet.Dispose(); map.Clear(); }
    }
}
