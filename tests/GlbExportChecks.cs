using System;
using System.IO;
using System.Linq;
using System.Text;

namespace MouseFeat
{
    internal static class GlbExportChecks
    {
        static int Bin(byte[] bytes){return 20+BitConverter.ToInt32(bytes,12);}
        static string Json(byte[] bytes){return Encoding.UTF8.GetString(bytes,20,Bin(bytes)-20);}
        static void Reject(Pet pet,string name)
        {
            try{GlbExport.Single(pet,name);}
            catch(InvalidDataException){return;}
            throw new Exception("GLB export accepted invalid selection or data");
        }

        // Add a nested decoy key and quoted delimiters. Preserve the dog model
        // unchanged except for JSON metadata and the second take's name.
        static byte[] WithMetadata(byte[] model,string json)
        {
            byte[] utf8=Encoding.UTF8.GetBytes(json);
            int size=(utf8.Length+3)&~3;
            using(var stream=new MemoryStream())
            using(var output=new BinaryWriter(stream)){
                output.Write(model,0,8);
                output.Write(20+size+model.Length-Bin(model));
                output.Write(size);
                output.Write(model,16,4);
                output.Write(utf8);
                while(stream.Position<20+size)output.Write((byte)' ');
                output.Write(model,Bin(model),model.Length-Bin(model));
                return stream.ToArray();
            }
        }

        internal static void Run()
        {
            byte[] original=Import.Resource("kit/examples/dog/dog.glb");
            Pet dog=MeshAsset.Import(original,"麦芽");
            string mapping=dog.Mapping;
            const string clip="Dog_Run";
            double seconds;
            using(var view=new NativePreview(dog,0)){
                seconds=view.Catalog.Seconds(clip);
                Checks.Require(view.Catalog.Names.Length>1 && seconds>0,"dog model has several animations");
            }

            byte[] file=GlbExport.Single(dog,clip);
            Checks.Require(MeshAsset.Bytes(dog).SequenceEqual(original) && dog.Mapping==mapping,"export changed source GLB");
            Checks.Require(file.Length<original.Length && file.Length%4==0 &&
                original.Skip(Bin(original)).SequenceEqual(file.Skip(Bin(file))),"single animation preserves entire BIN chunk");
            Pet imported=MeshAsset.Import(file,"麦芽跑步");
            using(var view=new NativePreview(imported,0)){
                Checks.Require(view.Catalog.Names.SequenceEqual(new[]{clip}) &&
                    view.Catalog.Seconds(clip)==seconds,"only selected take is visible after reimport");
            }
            Checks.Require(GlbExport.Single(imported,clip).SequenceEqual(file),"single-take export is lossless");
            Reject(imported,"Dog_Walk");
            Reject(dog,"Missing");
            Reject(dog,"");
            Reject(Packs.BuiltIns()[0],clip);
            var broken=dog.Copy();
            broken.Mesh=Convert.ToBase64String(original,0,original.Length-4);
            Reject(broken,clip);

            const string extra="\"extras\":{\"animations\":[{\"note\":\"麦芽 \\\" ] }\"}],\"value\":1.2345678901234567890e-17}";
            string json=Json(original).Replace("\"animations\":",extra+",\"\\u0061nimations\" : \n")
                .Replace("\"Dog_Chase\"","\"Dog_Boost\"");
            var duplicate=MeshAsset.Import(WithMetadata(original,json),"重名动作");
            const string alias="Dog_Boost (2)";
            using(var view=new NativePreview(duplicate,0)){
                Checks.Require(view.Catalog.Names.Contains(alias),"native duplicate take labels");
                seconds=view.Catalog.Seconds(alias);
            }
            byte[] duplicateFile=GlbExport.Single(duplicate,alias);
            Checks.Require(Json(duplicateFile).Contains(extra),"escaped key, nested extras and numeric precision");
            using(var view=new NativePreview(duplicateFile)){
                Checks.Require(view.Catalog.Names.SequenceEqual(new[]{"Dog_Boost"}) &&
                    view.Catalog.Seconds("Dog_Boost")==seconds,"duplicate selects original slot without renaming");
            }
            Console.WriteLine("PASS single-animation GLB export, native reimport, byte fidelity and invalid input");
        }
    }
}
