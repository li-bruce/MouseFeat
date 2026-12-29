using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    internal static class AssetChecks
    {
        static void Rejected(string path,string json)
        {
            File.WriteAllText(path,json);
            try {Import.Load(path);}
            catch(InvalidDataException){return;}
            throw new Exception("Accepted invalid atlas "+json);
        }

        internal static void Run()
        {
            var dir=Directory.CreateDirectory(Path.Combine(Path.GetTempPath(),"MouseFeat-ase-"+Guid.NewGuid().ToString("N"))).FullName;
            try {
                string path=Path.Combine(dir,"cat.json");
                string image=Path.ChangeExtension(path,".png");
                // Offset, trimmed cells on a two-row atlas detect accidental
                // cropping at (0,0) and sorting by image position.
                var cells=Enumerable.Range(0,3).Select(i=>new {
                    filename="cat "+i+".ase",
                    frame=new {x=i==1?6:1, y=i==0?5:1, w=3,h=3},
                    rotated=false,trimmed=true,
                    spriteSourceSize=new {x=7+i,y=11,w=3,h=3},
                    sourceSize=new {w=32,h=32},
                    duration=i==1?100:50
                }).ToArray();
                var colors=new[]{Color.Red,Color.Blue,Color.Green};
                using(var atlas=new Bitmap(10,10)){
                    for(int i=0;i<cells.Length;i++)atlas.SetPixel(cells[i].frame.x+1,cells[i].frame.y+1,colors[i]);
                    atlas.Save(image,ImageFormat.Png);
                }
                var meta=new {image="cat.png",size=new {w=10,h=10},frameTags=new[]{
                    new {name="idle",from=0,to=2,direction="forward"},
                    new {name="LOOK",from=0,to=2,direction="reverse"},
                    new {name="play",from=1,to=1,direction="forward"}
                }};
                var writer=new JavaScriptSerializer();
                string json=writer.Serialize(new {frames=cells,meta=meta});
                string hash=writer.Serialize(new {frames=cells.Reverse().ToDictionary(c=>c.filename),meta=meta});
                foreach(string input in new[]{json,hash}) {
                    File.WriteAllText(path,input);
                    Pet pet=Import.Load(path);
                    byte[] bytes=Convert.FromBase64String(pet.Animation);
                    using(var clips=new Clips(bytes)) {
                        Checks.Require(clips.Name=="cat" && clips.Actions.SequenceEqual(new[]{"idle","look","play"}),"Aseprite partial action tags");
                        Checks.Require(clips.Frames(0)==4 && clips.Rate(0)==20 && clips.Rate(14)==10,"variable holds");
                    }
                    using(var zip=new ZipArchive(new MemoryStream(bytes),ZipArchiveMode.Read))
                    using(var stream=zip.GetEntry("look.png").Open())
                    using(var strip=new Bitmap(stream)) {
                        int[] order={2,1,1,0};
                        for(int f=0;f<order.Length;f++){
                            int i=order[f];
                            Checks.Require(strip.GetPixel(32*f+8+i,12).ToArgb()==colors[i].ToArgb(),"Aseprite frame offsets, order and alpha");
                        }
                    }
                }
                var ping=AsepriteTiming.Fit("look",0,2,"pingpong",new[]{100,100,100},32);
                Checks.Require(ping.Indices.SequenceEqual(new[]{0,1,2,1}),"loop endpoints");
                foreach(string bad in new[]{json.Replace("cat.png","../cat.png"),json.Replace("cat.png","other.png"),
                    json.Replace("\"idle\"","\"stretch\""),json.Replace("\"LOOK\"","\"Idle\""),
                    json.Replace("\"LOOK\"","\"unknown\""),json.Replace("\"rotated\":false","\"rotated\":true"),
                    json.Replace("\"to\":2","\"to\":3"),json.Replace("\"w\":10","\"w\":8193"),
                    json.Replace("\"x\":6","\"x\":9"),json.Replace("\"y\":11","\"y\":31"),
                    json.Replace("\"duration\":50","\"duration\":0"),json.Replace("\"h\":32","\"h\":64"),
                    json.Replace("frameTags","tags"),hash.Replace("cat 1.ase","cat 9.ase")}) Rejected(path,bad);
                File.Delete(image);
                Rejected(path,json);
                Console.WriteLine("PASS Aseprite array/hash, tagged frames, holds, trim offsets, directions and bounded inputs");
            } finally { Directory.Delete(dir,true); }
        }
    }
}
