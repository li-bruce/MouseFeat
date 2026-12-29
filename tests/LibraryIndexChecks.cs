using System;
using System.IO;
using System.Linq;
using System.Windows.Media.Imaging;

namespace MouseFeat
{
    internal static class LibraryIndexChecks
    {
        static BitmapSource Verify(LibraryIndex index,Pet stub,bool expectModel,bool expectSprite)
        {
            Checks.Require(stub.Animation==null && stub.Profile==null && stub.Image==null && stub.Body==null,"name-only personal entry");
            BitmapSource img;bool model,sprite;
            Checks.Require(index.Thumbnail(stub,out img,out model,out sprite) &&
                model==expectModel && sprite==expectSprite && img.IsFrozen && img.PixelWidth==186 && img.PixelHeight==126,
                "gallery image and type "+stub.Name);
            return img;
        }

        internal static void Run()
        {
            string previous=Environment.GetEnvironmentVariable("MOUSEFEAT_DATA");
            string scratch=Path.Combine(Path.GetTempPath(),"MouseFeat-library-"+Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(scratch);
            try {
                Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",scratch);
                var bird=Import.Bird();
                bird.Name="TestBird";
                Packs.Save(bird);
                string file=Path.Combine(Packs.Folder,"pet-TestBird.pet.json");
                byte[] original=File.ReadAllBytes(file);
                var index=new LibraryIndex();
                var first=index.Scan().Single();
                Verify(index,first,false,true);
                string cache=Directory.GetFiles(Path.Combine(scratch,"Cache")).Single();
                byte[] good=File.ReadAllBytes(cache);
                Checks.Require(good.Length>186*126*4 && good.Length<186*126*4+128,"fixed-size thumbnail");

                // An exclusive file lock makes a second Packs.Read fail. A warm
                // listing must be able to display the thumbnail without it.
                var warm=new LibraryIndex();
                Pet stub;
                using(var locked=new FileStream(file,FileMode.Open,FileAccess.Read,FileShare.None)){
                    stub=warm.Scan().Single();
                    Verify(warm,stub,false,true);
                }
                Checks.Require(warm.Resolve(stub).Animation==bird.Animation,"reload original on demand");
                var draft=bird.Copy();
                BitmapSource image;bool model,sprite;
                Checks.Require(Object.ReferenceEquals(draft,warm.Resolve(draft)) &&
                    !warm.Thumbnail(draft,out image,out model,out sprite),"draft with identical name is not indexed");
                Checks.Require(original.SequenceEqual(File.ReadAllBytes(file)),"scan must not write source");

                // Never load an archive that was replaced with another name.
                draft.Name="testbird";
                Packs.Export(draft,file);
                bool rejected=false;
                try {warm.Resolve(stub);}catch(InvalidDataException){rejected=true;}
                Checks.Require(rejected,"resolve requires exact canonical name");

                File.WriteAllBytes(file,original);
                File.SetLastWriteTimeUtc(file,DateTime.UtcNow.AddMinutes(-15));
                Verify(index,index.Scan().Single(),false,true);
                var updated=File.ReadAllBytes(cache);
                Checks.Require(!good.SequenceEqual(updated),"source stamp invalidation");
                var damaged=(byte[])updated.Clone();
                damaged[damaged.Length-1]^=127;
                File.WriteAllBytes(cache,damaged);
                Verify(index,index.Scan().Single(),false,true);
                Checks.Require(updated.SequenceEqual(File.ReadAllBytes(cache)),"bad cache pixels rebuilt");
                index.Forget(bird.Name);
                Checks.Require(!File.Exists(cache) && File.Exists(file),"forget removes only its own cache");

                // A foreign file in the cache must survive both save and removal.
                File.WriteAllText(cache,"foreign");
                Verify(index,index.Remember(bird),false,true);
                index.Forget(bird.Name);
                Checks.Require(File.ReadAllText(cache)=="foreign","preserve foreign cache");
                File.WriteAllText(Path.Combine(Packs.Folder,"pet-broken.pet.json"),"{");
                var cat=ProjectProfile.Snapshot(Packs.BuiltIns()[0],new Options{Cat3D=true},"TestCat");
                Packs.Save(cat);
                Verify(index,index.Remember(cat),true,false);
                // Simulate a valid portrait from the previous renderer. The
                // source and format stamps are still correct after an upgrade.
                string portrait=Path.Combine(scratch,"Cache","thumb-TestCat.mfp");
                var latest=File.ReadAllBytes(portrait);
                var legacy=(byte[])latest.Clone();
                uint old=2166136261u ^ legacy[24];
                for(int i=29;i<legacy.Length;i++)old=unchecked((old^legacy[i])*16777619u);
                BitConverter.GetBytes(old).CopyTo(legacy,25);
                File.WriteAllBytes(portrait,legacy);
                var all=new LibraryIndex();
                var listed=all.Scan();
                Checks.Require(!legacy.SequenceEqual(latest) && latest.SequenceEqual(File.ReadAllBytes(portrait)),
                    "refresh old 3D portrait without resaving project");
                Checks.Require(listed.Select(p=>p.Name).SequenceEqual(new[]{"TestBird","TestCat"}),"sorted library skips broken pet");
                Verify(all,listed[0],false,true);
                Verify(all,listed[1],true,false);
                Checks.Require(ProjectProfile.IsModel(all.Resolve(listed[1])),"reload 3D project");
                Console.WriteLine("PASS lazy personal library, warm cache, stale and damaged thumbnails, safe selection and removal");
            }
            finally {
                Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",previous);
                Directory.Delete(scratch,true);
            }
        }
    }
}
