using System;
using System.IO;
using System.Linq;

namespace MouseFeat
{
    internal static class CasePreferencesChecks
    {
        internal static void Run()
        {
            string previous=Environment.GetEnvironmentVariable("MOUSEFEAT_DATA");
            string temp=Directory.CreateDirectory(Path.Combine(Path.GetTempPath(),"MouseFeat-cases-"+Guid.NewGuid().ToString("N"))).FullName;
            try{
                Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",temp);
                var cat=Packs.BuiltIns()[0];
                var book=BehaviorBook.Defaults();
                book.Mode="interact"; book.IconPlay=true; book.Rules[0].Chance=83;
                book.Notes["look"]="抬头，迟疑一下";
                book.Rules[3].B=BehaviorBook.Gestures.Select(g=>new BehaviorStep(g.Key,g.Ms)).ToList();
                book.Save(cat.Name);
                var copy=BehaviorBook.Load(cat.Name);
                Checks.Require(copy.Rules[3].B.Select(s=>s.Action).SequenceEqual(BehaviorBook.Gestures.Select(g=>g.Key)),
                    "procedural poses round trip");
                Checks.Require(copy.Mode=="interact" && copy.IconPlay && copy.Rules[0].Chance==83 &&
                    copy.Notes["look"]==book.Notes["look"],"interaction settings round trip");
                var shared=BehaviorBook.ReadFile(BehaviorBook.FileName(cat.Name));
                Checks.Require(!shared.IconPlay && shared.Mode=="companion" && shared.Rules[0].Chance==83,
                    "import rules without desktop permissions");
                copy.Rules[1].Trigger=copy.Rules[0].Trigger;
                try {copy.Save(cat.Name);throw new Exception("duplicate trigger accepted");}
                catch(InvalidDataException){}
                Checks.Require(BehaviorBook.Load(cat.Name).Rules[1].Trigger=="bodyTap","invalid book preserves previous file");
                var legacy=new Options();
                ActivityPolicy.Read(legacy,new System.Collections.Generic.Dictionary<string,object>{
                    {"LookWeight",0},{"StretchWeight",0},{"GroomWeight",0},{"PlayWeight",0}});
                Checks.Require(ActivityPolicy.Weights(legacy).Sum()==0 && !legacy.WanderEnabled && !legacy.CuriousEnabled,
                    "disabled legacy library stays disabled");
                var seven=new System.Collections.Generic.Dictionary<string,object>{
                    {"LookWeight",0},{"StretchWeight",0},{"GroomWeight",0},{"PlayWeight",0},
                    {"ArchWeight",0},{"BallWeight",0},{"LickWeight",0}};
                ActivityPolicy.Read(legacy,seven);
                Checks.Require(legacy.FocusWeight==0,"an all-off seven-action profile must stay off");
                seven["LickWeight"]=3;
                ActivityPolicy.Read(legacy,seven);
                Checks.Require(legacy.FocusWeight==2 && legacy.WanderEnabled && legacy.CuriousEnabled,
                    "enabled legacy feline actions opt into focus and exploration");
                seven["FocusWeight"]=0;
                ActivityPolicy.Read(legacy,seven);
                Checks.Require(legacy.FocusWeight==0,"explicit focus opt-out survives migration");
                Checks.Require(ActivityPolicy.ArrivalWeights(legacy).SequenceEqual(new[]{4,2,4}),
                    "legacy files get separate arrival defaults");
                foreach(int bad in new[]{-1,11}){
                    bool rejected=false;
                    try{ActivityPolicy.Validate(new Options{ArrivalSpinWeight=bad});}
                    catch(InvalidDataException){rejected=true;}
                    Checks.Require(rejected,"reject out-of-range arrival weight");
                    rejected=false;
                    try{ActivityPolicy.Validate(new Options{FocusWeight=bad});}
                    catch(InvalidDataException){rejected=true;}
                    Checks.Require(rejected,"reject out-of-range focus weight");
                }
                ActivityPolicy.Copy(legacy,new Options());
                Checks.Require(ActivityPolicy.Weights(legacy).SequenceEqual(new[]{4,3,2,1,1,2,3,2}),"default feline weights");
                // Simulate an existing installation with only options.json.
                var flat=new Options{Size=149,Distance=76,Response=29,QuietRadius=26,FreeMode=2,LookWeight=9,WanderEnabled=false,
                    ArrivalPounceWeight=0,ArrivalSpinWeight=0,ArrivalProbeWeight=0,
                    ArchWeight=5,BallWeight=7,LickWeight=9,FocusWeight=0,BoostPercent=48,PortalClicks=6,Economy=false,ScenePointer="wand"};
                Packs.SaveOptions(flat);
                var model=CasePreferences.Open(cat,false,"",null,true,flat);
                Checks.Require(model.Cat3D && model.Size==100 && model.FreeMode==1 && model.ScenePointer=="" &&
                    model.Distance==12 && model.Response==70 && model.QuietRadius==18 && model.Economy,"3D opens with its own defaults");
                Checks.Require(ActivityPolicy.Weights(model).Count(x=>x>0)==4 && !model.WanderEnabled && !model.CuriousEnabled &&
                    model.BoostPercent==0 && model.PortalClicks==0 && !model.ChasePlay,"simple cat starts with fewer motions");
                model.Size=74;
                model.EffectiveQuietRadius=33;
                model.CatRig="{\"version\":1,\"body\":1.05}";
                Checks.Require(CasePreferences.Open(cat,false,"",null,true,flat).Size==100 &&
                    !Directory.Exists(Path.Combine(temp,"Cases")) && Packs.LoadOptions().Size==149,
                    "previewing a case neither persists edits nor changes the desktop");
                CasePreferences.Apply(flat,model);
                var active=Packs.LoadOptions();
                var restored=CasePreferences.Open(cat,false,"",null,false,active);
                Checks.Require(restored.Size==149 && restored.FreeMode==2 && restored.LookWeight==9 &&
                    restored.EffectiveQuietRadius==26 && active.EffectiveQuietRadius==33 &&
                    ActivityPolicy.ArrivalWeights(restored).Sum()==0 && ActivityPolicy.ArrivalWeights(active).Sum()==0 &&
                    restored.ArchWeight==5 && restored.BallWeight==7 && restored.LickWeight==9 &&
                    restored.FocusWeight==0 && active.FocusWeight==0 && !restored.WanderEnabled && restored.CuriousEnabled &&
                    restored.BoostPercent==48 && restored.PortalClicks==6 && restored.ScenePointer=="wand" &&
                    restored.CatRig=="" && !restored.Economy,"first switch preserves the legacy 2D configuration");

                var laser=CasePreferences.Open(cat,false,"laser",null,true,active);
                Checks.Require(laser.Cat3D && laser.CatRig=="" && laser.Size==100 && laser.SceneDistance==15,
                    "3D laser does not inherit ink-cat rig or size");
                laser.ScenePointer="wand";laser.SceneDistance=32;laser.FreeDelay=17;laser.EffectiveQuietRadius=12;
                CasePreferences.Apply(active,laser);
                var savedLaser=Packs.LoadOptions();
                Checks.Require(savedLaser.FullCat && savedLaser.Selected=="黑炭" && savedLaser.Scene=="" &&
                    savedLaser.ScenePointer=="wand" && savedLaser.Distance==32 && savedLaser.QuietRadius==12,
                    "legacy active laser upgrades to the full cat");
                var laser2D=CasePreferences.Open(cat,false,"laser",null,false,laser);
                Checks.Require(!laser2D.Cat3D && laser2D.ScenePointer=="laser" && laser2D.SceneDistance==15 &&
                    laser2D.EffectiveQuietRadius==18 && laser2D.QuietRadius==33,
                    "2D laser defaults independent of 3D");
                CasePreferences.Apply(laser,laser2D);
                var full=CasePreferences.Open(Packs.FullCatPet(),false,"",null,true,Packs.LoadOptions());
                Checks.Require(full.FullCat && full.ScenePointer=="wand" && full.Distance==32 && full.FreeDelay==17 &&
                    full.QuietRadius==12 && full.ChasePlay,"legacy inactive laser is the fallback for the new card");
                full.ScenePointer="none";full.Distance=17;
                CasePreferences.Apply(laser2D,full);
                var later=CasePreferences.Open(Packs.FullCatPet(),false,"",null,true,laser2D);
                Checks.Require(later.ScenePointer=="none" && later.Distance==17,"a saved full cat overrides the retired card");
                var clone=ProjectProfile.Snapshot(Packs.FullCatPet(),later,"黑炭");
                Checks.Require(!clone.FullCat && !CasePreferences.Open(clone,false,"",null,true,later).FullCat,
                    "a same-name personal copy cannot acquire the built-in identity");
                CasePreferences.Apply(full,laser2D);
                var laser3D=CasePreferences.Open(cat,false,"laser",null,true,Packs.LoadOptions());
                Checks.Require(laser3D.ScenePointer=="wand" && laser3D.SceneDistance==32 && laser3D.FreeDelay==17 &&
                    laser3D.EffectiveQuietRadius==12 && laser3D.QuietRadius==33,
                    "3D laser settings return after switching");
                Checks.Require(CasePreferences.Open(cat,false,"",null,true,laser2D).CatRig==model.CatRig,
                    "3D ink-cat rig survives a roundtrip");

                var preset=laser.Copy();preset.SceneName="追羽毛";preset.SceneResponse=34;preset.BallWeight=9;preset.FocusWeight=6;
                preset.ArrivalPounceWeight=7;preset.ArrivalSpinWeight=0;preset.ArrivalProbeWeight=8;preset.CuriousEnabled=false;
                LocalScenes.Save(preset);
                Checks.Require(ActivityPolicy.ArrivalWeights(LocalScenes.All().Single()).SequenceEqual(new[]{7,0,8}),
                    "personal scenes carry arrival gestures");
                var custom=CasePreferences.Open(cat,false,"laser",preset,true,laser2D);
                custom.SceneResponse=66;custom.EffectiveQuietRadius=44;
                CasePreferences.Apply(laser2D,custom);
                CasePreferences.Apply(custom,flat);
                Checks.Require(CasePreferences.Open(cat,false,"laser",preset,true,flat).SceneResponse==66 &&
                    CasePreferences.Open(cat,false,"laser",preset,true,flat).EffectiveQuietRadius==44 &&
                    CasePreferences.Open(cat,false,"laser",preset,true,flat,true).EffectiveQuietRadius==12 &&
                    CasePreferences.Open(cat,false,"laser",preset,true,flat,true).SceneResponse==34 &&
                    LocalScenes.All().Single().SceneResponse==34 && LocalScenes.All().Single().BallWeight==9 &&
                    LocalScenes.All().Single().FocusWeight==6 && !LocalScenes.All().Single().CuriousEnabled,
                    "named scene keeps both original and applied settings");

                model.WanderEnabled=false;model.CuriousEnabled=true;
                var project=ProjectProfile.Snapshot(cat,model,"自制墨团");
                Packs.Save(project);
                var personal=CasePreferences.Open(Packs.Custom().Single(),false,"",null,true,flat);
                Checks.Require(personal.EffectiveQuietRadius==33 && !personal.WanderEnabled && personal.CuriousEnabled,
                    "exported project keeps its authored quiet radius and exploration switches");
                personal.EffectiveQuietRadius=7;
                personal.Size=82;personal.GroomWeight=10;
                CasePreferences.Apply(flat,personal);
                CasePreferences.Apply(personal,flat);
                Checks.Require(CasePreferences.Open(project,false,"",null,true,flat).GroomWeight==10 &&
                    CasePreferences.Open(project,false,"",null,true,flat).EffectiveQuietRadius==7 &&
                    CasePreferences.Open(project,true,"",null,true,flat).EffectiveQuietRadius==33 &&
                    CasePreferences.Open(project,true,"",null,true,flat).GroomWeight==2,
                    "fresh imports never inherit archived preferences");
                string source=Path.Combine(Packs.Folder,"pet-"+project.Name+".pet.json");
                File.SetLastWriteTimeUtc(source,DateTime.UtcNow.AddDays(-1));
                var replaced=CasePreferences.Open(project,false,"",null,true,flat);
                Checks.Require(replaced.Size==model.Size && replaced.CatRig==model.CatRig,
                    "changed project uses its embedded rig and authored follow defaults");
                foreach(string file in Directory.GetFiles(Path.Combine(temp,"Cases"),"case-*.json"))
                    File.WriteAllText(file,"{\"Size\":-1}");
                Checks.Require(CasePreferences.Open(cat,false,"",null,true,flat).Size==100 &&
                    Packs.LoadOptions().Size==149,"bad archive cannot corrupt the active selection");
                var coatOnly=new Options{Selected="蜜橘",Cat3D=true};
                CasePreferences.Apply(flat,coatOnly);
                Checks.Require(Packs.LoadOptions().CatRig=="{\"version\":1}" && coatOnly.CatRig==Packs.LoadOptions().CatRig,
                    "personal 3D selection persists a default rig without edited keys");
            }
            finally{
                Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",previous);
                Directory.Delete(temp,true);
            }
            Console.WriteLine("PASS separate 2D/3D case preferences, legacy migration, named scenes, replacement and corruption");
        }
    }
}
