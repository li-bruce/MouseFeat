using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace MouseFeat
{
    // The gallery keeps names and frozen portraits, never a second copy of a
    // personal pet's Base64 artwork. Only a selected entry becomes a full Pet.
    internal sealed class LibraryIndex
    {
        const string Prefix="pet-", Suffix=".pet.json";
        const long Magic=0x31424D554854464D; // MFTHUMB1, little endian
        const int Width=186,Height=126,Stride=Width*4,Bytes=Stride*Height;
        const int Header=8+8+8+1+4; // version, source UTC ticks, length, type, checksum
        const byte Model=1,Sprite=2;
        // The new gallery camera leaves room for ears and tails. Frame-pack
        // thumbnails are unchanged. Never rewrite the user's source asset.
        const uint ModelPreviewRevision=2,VectorPreviewRevision=1;
        sealed class Row
        {
            public string Name;
            public BitmapSource Image;
            public byte Kind;
        }

        // Pet is a sealed reference type without value equality. A different
        // object bearing the same name (e.g. a draft) must never be substituted.
        readonly Dictionary<Pet,Row> rows=new Dictionary<Pet,Row>();
        readonly HashSet<string> reserved=new HashSet<string>(
            Packs.BuiltIns().Select(p=>p.Name),StringComparer.OrdinalIgnoreCase){"蓝羽"};
        byte[] buffer; // One scratch array reused across scans, allocated on demand.

        FileInfo Source(string name)
        {
            Packs.ValidateName(name);
            if(reserved.Contains(name))throw new InvalidDataException("内置桌宠不能作为个人作品。");
            var file=new FileInfo(Path.Combine(Packs.Folder,Prefix+name+Suffix));
            if(!file.Exists || (file.Attributes&FileAttributes.ReparsePoint)!=0 ||
                file.Length<=0 || file.Length>17*1024*1024)
                throw new InvalidDataException("个人作品缺失、过大或不是常规文件，请重新导入。");
            return file;
        }

        static Pet Read(FileInfo source,string name)
        {
            var pet=Packs.Read(source.FullName);
            if(!String.Equals(pet.Name,name,StringComparison.Ordinal))
                throw new InvalidDataException("个人作品名称与文件名不一致，请重新导入。");
            return pet;
        }

        public Pet Resolve(Pet entry)
        {
            Row row;
            if(entry==null || !rows.TryGetValue(entry,out row))return entry;
            if(entry.Name!=row.Name)throw new InvalidDataException("作品索引已变化，请重新打开工坊。");
            // Never trust the cache to authorize loading an asset.
            return Read(Source(row.Name),row.Name);
        }

        public bool Thumbnail(Pet entry,out BitmapSource img,out bool model,out bool sprite)
        {
            Row row;
            img=null;model=sprite=false;
            if(entry==null || !rows.TryGetValue(entry,out row))return false;
            img=row.Image;model=row.Kind==Model;sprite=row.Kind==Sprite;
            return true;
        }

        public Pet[] Scan()
        {
            rows.Clear();
            var sorted=new SortedDictionary<string,Pet>(StringComparer.OrdinalIgnoreCase);
            string[] files;
            try {files=Directory.GetFiles(Packs.Folder,Prefix+"*"+Suffix);}
            catch(IOException){return new Pet[0];}
            catch(UnauthorizedAccessException){return new Pet[0];}
            foreach(string path in files){
                try {
                    string file=Path.GetFileName(path);
                    if(file.Length<=Prefix.Length+Suffix.Length)continue;
                    string name=file.Substring(Prefix.Length,file.Length-Prefix.Length-Suffix.Length);
                    FileInfo source=Source(name);
                    if(!String.Equals(source.FullName,path,StringComparison.OrdinalIgnoreCase) || sorted.ContainsKey(name))continue;
                    var row=new Row{Name=name};
                    if(!Cached(row,source))Build(row,source,Read(source,name));
                    sorted.Add(name,Register(row));
                }
                catch(InvalidDataException){} // One broken pack cannot hide the other cards.
                catch(IOException){}
                catch(UnauthorizedAccessException){}
            }
            return sorted.Values.ToArray();
        }

        Pet Register(Row row)
        {
            var stub=new Pet{Name=row.Name};
            rows.Add(stub,row);
            return stub;
        }

        // Call after Packs.Save. Regenerate even if an edit has the same size
        // and happens inside the file system's timestamp resolution.
        public Pet Remember(Pet pet)
        {
            var row=new Row{Name=pet.Name};
            Build(row,Source(pet.Name),pet);
            return Register(row);
        }

        void Build(Row row,FileInfo source,Pet pet)
        {
            var opts=new Options();
            bool model=ProjectProfile.IsModel(pet);
            if(model)ProjectProfile.Read(pet,opts);
            row.Kind=(model || pet.IsMesh)?Model:!String.IsNullOrEmpty(pet.Animation)?Sprite:(byte)0;
            row.Image=Stage.Portrait(pet,0,0,model,opts.CatRig);
            if(row.Image.PixelWidth!=Width || row.Image.PixelHeight!=Height || row.Image.Format!=PixelFormats.Pbgra32)return;
            try {Write(row,source);}
            catch(IOException){} // A read-only or missing cache is non-fatal.
            catch(UnauthorizedAccessException){}
        }

        // No decoder or serializer reads cache bytes. Fixed dimensions and
        // byte counts are defined here, never taken from the file.
        string CacheFile(string name,bool create=false)
        {
            var folder=new DirectoryInfo(Path.Combine(Packs.Root,"Cache"));
            if(!folder.Exists && create)folder.Create();
            folder.Refresh();
            if(!folder.Exists || (folder.Attributes&FileAttributes.ReparsePoint)!=0)return null;
            string path=Path.Combine(folder.FullName,"thumb-"+name+".mfp");
            if(File.Exists(path) && (File.GetAttributes(path)&FileAttributes.ReparsePoint)!=0)return null;
            return path;
        }

        uint Checksum(byte kind)
        {
            // Detect accidental corruption only. Source validation happens on selection.
            unchecked {
                uint hash=2166136261u^kind;
                if(kind==Model)hash^=ModelPreviewRevision<<16;
                if(kind==0)hash^=VectorPreviewRevision<<16;
                for(int i=0;i<Bytes;i++)hash=(hash^buffer[i])*16777619u;
                return hash;
            }
        }

        bool Cached(Row row,FileInfo source)
        {
            try {
                string path=CacheFile(row.Name);
                if(path==null || !File.Exists(path))return false;
                using(var reader=new BinaryReader(File.OpenRead(path))){
                    if(reader.BaseStream.Length!=Header+Bytes || reader.ReadInt64()!=Magic ||
                       reader.ReadInt64()!=source.LastWriteTimeUtc.Ticks || reader.ReadInt64()!=source.Length)return false;
                    byte kind=reader.ReadByte();
                    if(kind>Sprite)return false;
                    uint expected=reader.ReadUInt32();
                    if(buffer==null)buffer=new byte[Bytes];
                    int offset=0;
                    while(offset<Bytes){
                        int n=reader.Read(buffer,offset,Bytes-offset);
                        if(n==0)return false;
                        offset+=n;
                    }
                    if(expected!=Checksum(kind))return false;
                    var image=BitmapSource.Create(Width,Height,192,192,PixelFormats.Pbgra32,null,buffer,Stride);
                    image.Freeze();
                    row.Image=image;row.Kind=kind;
                    return true;
                }
            }
            catch(IOException){return false;}
            catch(UnauthorizedAccessException){return false;}
        }

        static bool Owned(string path)
        {
            using(var reader=new BinaryReader(File.OpenRead(path)))
                return reader.BaseStream.Length>=8 && reader.ReadInt64()==Magic;
        }

        void Write(Row row,FileInfo source)
        {
            string path=CacheFile(row.Name,true);
            if(path==null)return;
            if(buffer==null)buffer=new byte[Bytes];
            row.Image.CopyPixels(buffer,Stride,0);
            string temp=Path.Combine(Path.GetDirectoryName(path),Guid.NewGuid().ToString("N")+".tmp");
            bool created=false;
            try {
                using(var file=new FileStream(temp,FileMode.CreateNew,FileAccess.Write,FileShare.None))
                using(var writer=new BinaryWriter(file)){
                    created=true;
                    writer.Write(Magic);writer.Write(source.LastWriteTimeUtc.Ticks);writer.Write(source.Length);
                    writer.Write(row.Kind);writer.Write(Checksum(row.Kind));writer.Write(buffer);
                }
                if(!File.Exists(path))File.Move(temp,path);
                else if(Owned(path))File.Replace(temp,path,null);
                else return;
                created=false;
            } finally {if(created)File.Delete(temp);}
        }

        public void Forget(string name)
        {
            var matches=rows.Where(x=>String.Equals(x.Value.Name,name,StringComparison.OrdinalIgnoreCase)).ToArray();
            if(matches.Length==0)return;
            foreach(var match in matches)rows.Remove(match.Key);
            try {
                string path=CacheFile(matches[0].Value.Name);
                if(path!=null && File.Exists(path) && Owned(path))File.Delete(path);
            }
            catch(IOException){}
            catch(UnauthorizedAccessException){}
        }
    }
}
