using System;
using System.IO;

namespace MouseFeat
{
    internal sealed partial class Studio
    {
        string BehaviorName()
        {
            // A personal 3D pet may have had this name before the upgrade.
            if(pet.FullCat && pet.Name==fullCat.Name &&
                File.Exists(Path.Combine(Packs.Root,"Pets","pet-黑炭.pet.json")))return "黑炭（内置）";
            return pet.Name;
        }

        BehaviorBook LoadBehaviorBook()
        {
            string name=BehaviorName();
            var book=imported || pet.Name!=baseline.Name ? BehaviorBook.Defaults() :
                SimpleCat && !File.Exists(BehaviorBook.FileName(name))?BehaviorBook.SimpleDefaults():BehaviorBook.Load(name);
            // The case can also be edited in the ordinary settings panel.
            book.Pointer=options.ScenePointer=="laser" || options.ScenePointer=="wand" || options.ScenePointer=="none"
                ?options.ScenePointer:"global";
            return book;
        }

        void ApplyBehaviorBook(BehaviorBook book)
        {
            if(!is3D || scene!=0 || !Feline)throw new InvalidOperationException("请先打开 3D 猫咪。");
            book.Validate();
            if((imported || dirty || pet.Name!=baseline.Name) && NameTaken(pet.Name))
                throw new InvalidDataException("请先为修改的作品另存一个新名称。");
            string name=BehaviorName(), path=BehaviorBook.FileName(name);
            var previous=File.Exists(path)?BehaviorBook.Load(name):null;
            Options before=options.Copy();
            book.Save(name);
            try {
                options.ScenePointer=book.Pointer=="global"?"":book.Pointer;
                if(book.Pointer=="laser" || book.Pointer=="wand")options.ChasePlay=true;
                if(book.IconPlay)options.FreeMode=1;
                Apply();
            } catch {
                options=before;
                if(previous!=null)previous.Save(name);
                else if(File.Exists(path))File.Delete(path);
                throw;
            }
        }
    }
}
