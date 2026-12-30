using System;
using System.IO;
using System.Text;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    // Export one animation definition with the original model. BIN and all
    // accessors stay intact, including unreferenced samples from other takes.
    internal static class GlbExport
    {
        const int JsonStart=20; // GLB header (12) + first chunk header (8)

        internal static byte[] Single(Pet pet,string animationName)
        {
            if(pet==null || !pet.IsMesh || String.IsNullOrEmpty(animationName))
                throw new InvalidDataException("请先选择一个 GLB 动画片段。");

            byte[] raw=MeshAsset.Bytes(pet);
            int index,count;
            // The native reader validates lengths, alignment, JSON and the
            // single BIN layout. Its catalog also resolves blank/duplicate names
            // in original array order, exactly as the workshop displays them.
            using(var view=new NativePreview(raw)){
                count=view.Catalog.Names.Length;
                index=Array.IndexOf(view.Catalog.Names,animationName);
            }
            if(index<0)throw new InvalidDataException("原始 GLB 中没有这个动画片段。");
            if(count==1)return raw;

            int bin=JsonStart+BitConverter.ToInt32(raw,12);
            int first=AnimationArray(raw,bin), pos=first, selected=0, length=0;
            for(int i=0;i<count;i++){
                pos=SkipSpace(raw,pos,bin);
                if(pos>=bin || raw[pos]!='{')throw Invalid();
                int end=ObjectEnd(raw,pos,bin);
                if(i==index){selected=pos;length=end-pos;}
                pos=SkipSpace(raw,end,bin);
                if(pos>=bin || raw[pos]!=(i+1==count?']':','))throw Invalid();
                if(i+1<count)pos++;
            }

            // Splice UTF-8 slices rather than round-tripping floats through a
            // serializer. Only the two length words and array contents change.
            int removed=pos-first-length, pad=removed%4;
            byte[] output=new byte[raw.Length-removed+pad];
            Buffer.BlockCopy(raw,0,output,0,first);
            Buffer.BlockCopy(raw,selected,output,first,length);
            Buffer.BlockCopy(raw,pos,output,first+length,bin-pos);
            for(int i=0;i<pad;i++)output[bin-removed+i]=(byte)' ';
            Buffer.BlockCopy(raw,bin,output,bin-removed+pad,raw.Length-bin);
            Buffer.BlockCopy(BitConverter.GetBytes(output.Length),0,output,8,4);
            Buffer.BlockCopy(BitConverter.GetBytes(bin-removed+pad-JsonStart),0,output,12,4);
            return output;
        }

        static InvalidDataException Invalid()
        {
            return new InvalidDataException("无法定位 GLB 的动画数组，请从原始模型重新导出。");
        }
        static int SkipSpace(byte[] data,int pos,int limit)
        {
            while(pos<limit && data[pos]<=32)pos++;
            return pos;
        }
        static int StringEnd(byte[] data,int pos,int limit)
        {
            for(int i=pos+1;i<limit;i++){
                if(data[i]=='"')return i+1;
                if(data[i]=='\\')i++;
            }
            throw Invalid();
        }

        // Only the root property counts. Ignore matching names in extras and
        // quoted text. The ten letters can each be escaped as six JSON bytes.
        static int AnimationArray(byte[] data,int limit)
        {
            int depth=0;
            for(int i=JsonStart;i<limit;i++){
                switch(data[i]){
                    case (byte)'{':case (byte)'[':depth++;break;
                    case (byte)'}':case (byte)']':depth--;break;
                    case (byte)'"':
                        int stop=StringEnd(data,i,limit);
                        if(depth==1 && stop-i>=12 && stop-i<=62){
                            int colon=SkipSpace(data,stop,limit);
                            if(colon<limit && data[colon]==':'){
                                string key=Encoding.UTF8.GetString(data,i,stop-i);
                                if(new JavaScriptSerializer().Deserialize<string>(key)=="animations"){
                                    int open=SkipSpace(data,colon+1,limit);
                                    if(open>=limit || data[open]!='[')throw Invalid();
                                    return open+1;
                                }
                            }
                        }
                        i=stop-1;
                        break;
                }
            }
            throw Invalid();
        }

        static int ObjectEnd(byte[] data,int start,int limit)
        {
            int depth=1;
            for(int i=start+1;i<limit;i++){
                if(data[i]=='"')i=StringEnd(data,i,limit)-1;
                else if(data[i]=='{')depth++;
                else if(data[i]=='}' && --depth==0)return i+1;
            }
            throw Invalid();
        }
    }
}
