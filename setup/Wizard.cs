using System;
using System.IO;
using System.IO.Compression;
using System.Drawing;
using System.Windows.Forms;
using System.Linq;
using System.ComponentModel;
using System.Diagnostics;

partial class ECHOSetup {
    static readonly Color Ink=Color.FromArgb(18,19,23), PanelColor=Color.FromArgb(30,31,37),
        Gold=Color.FromArgb(255,215,58), Muted=Color.FromArgb(181,185,198);
    Panel[] pages=new Panel[4];
    Button next,back,cancel,browse;
    Label stage,amount,detail,percent,summary;
    CheckBox desktop,terminal,launch;
    TextBox folder;
    Panel bar,fill;
    int page;
    bool running;
    readonly bool existing=File.Exists(Marker) && File.ReadAllText(Marker)==Id;
    static T Place<T>(Control parent,T c,int x,int y,int w,int h) where T:Control {
        c.SetBounds(x,y,w,h);
        parent.Controls.Add(c);
        return c;
    }
    static Label Caption(Control parent,string text,int x,int y,int w,int h,float size,Color color,bool bold=false) {
        return Place(parent,new Label {Text=text,UseMnemonic=false,ForeColor=color,Font=new Font("Segoe UI",size,bold?FontStyle.Bold:FontStyle.Regular),TextAlign=ContentAlignment.MiddleLeft,AutoEllipsis=true},x,y,w,h);
    }
    static CheckBox Option(Control p,string name,int top,bool value) {
        return Place(p,new CheckBox {Text=name,Checked=value,ForeColor=Color.WhiteSmoke,Font=new Font("Segoe UI",10.5f)},2,top,550,31);
    }
    static Button Btn(Control parent,string title,int x,int y,int width,bool primary=false) {
        var b=Place(parent,new Button{Text=title,FlatStyle=FlatStyle.Flat,Cursor=Cursors.Hand,
            ForeColor=primary?Ink:Color.WhiteSmoke,BackColor=primary?Gold:PanelColor,
            Font=new Font("Segoe UI",10,FontStyle.Bold)},x,y,width,40);
        b.FlatAppearance.BorderSize=0;
        b.FlatAppearance.MouseOverBackColor=primary?Color.FromArgb(255,228,108):Color.FromArgb(51,53,63);
        return b;
    }
    ECHOSetup() {
        SuspendLayout();
        AutoScaleMode=AutoScaleMode.Dpi;AutoScaleDimensions=new SizeF(96,96);
        Text="Установка ECHO 4.0.0 · R4";
        Icon=Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        StartPosition=FormStartPosition.CenterScreen;
        FormBorderStyle=FormBorderStyle.FixedDialog;MaximizeBox=false;
        BackColor=Ink;ForeColor=Color.WhiteSmoke;ClientSize=new Size(650,460);
        Place(this,new PictureBox {Image=Icon.ToBitmap(),SizeMode=PictureBoxSizeMode.Zoom},32,22,38,38);
        Caption(this,"ECHO",82,20,98,40,18,Color.White,true);
        Caption(this,"4.0.0 · R4",186,25,126,34,10,Muted);
        stage=Caption(this,"",378,24,238,34,10,Gold,true);
        stage.TextAlign=ContentAlignment.MiddleRight;
        foreach(int line in new[]{82,381}) Place(this,new Panel{BackColor=PanelColor},0,line,650,1);
        for(int i=0;i<4;i++) pages[i]=Place(this,new Panel {Visible=false},34,97,582,270);
        var p=pages[0];
        Caption(p,existing?"Обновление ECHO":"Куда установить ECHO?",0,4,577,45,19,Color.White,true);
        Caption(p,existing?"Обновим приложение в текущей папке. Настройки и вход сохранятся.":"Выбери папку для установки плеера на этот компьютер.",1,56,577,32,10.5f,Muted);
        var well=Place(p,new Panel{BackColor=PanelColor},2,108,463,40);
        folder=Place(well,new TextBox{Text=Root,ReadOnly=existing,BorderStyle=BorderStyle.None,Font=new Font("Segoe UI",10.5f),ForeColor=Color.White,BackColor=PanelColor},10,10,442,22);
        browse=Btn(p,"Обзор…",477,108,102);
        browse.Enabled=!existing;
        browse.Click+=(o,e)=>{
            try { ChooseFolder(); }
            catch(Exception err) { MessageBox.Show(this,err.Message,"Папка недоступна",MessageBoxButtons.OK,MessageBoxIcon.Warning); }
        };
        amount=Caption(p,"",2,158,570,30,10,Muted);
        Caption(p,existing?"Чтобы сменить папку, сначала удали установленную версию через параметры Windows.":"Мастер создаст ярлык в меню «Пуск». На следующем шаге можно выбрать дополнительные параметры.",2,200,567,61,10,Muted);
        p=pages[1];
        Caption(p,"Параметры установки",0,2,577,43,19,Color.White,true);
        Caption(p,"Яндекс Музыка, локальные файлы и радио",2,51,565,32,12,Color.White,true);
        Caption(p,existing?"При обновлении старый дополнительный плеер будет убран. Вход и настройки ECHO сохранятся.":"Мастер добавит ECHO в меню «Пуск». Выбери дополнительные параметры.",2,87,570,50,10,Muted);
        Place(p,new Panel{BackColor=PanelColor},2,145,575,1);
        desktop=Option(p,"Создать ярлык на рабочем столе",156,!existing||File.Exists(Path.Combine(Desktop,"ECHO — Яндекс Музыка.lnk")));
        terminal=Option(p,"Добавить профиль в Windows Terminal",192,!existing||File.Exists(Path.Combine(Fragments,Y+".json")));
        summary=Caption(p,"",2,236,573,29,9.5f,Muted);
        p=pages[2];
        Caption(p,"Устанавливаем ECHO",0,24,577,45,19,Color.White,true);
        detail=Caption(p,"",2,93,460,35,11,Color.WhiteSmoke);
        percent=Caption(p,"",470,93,106,35,12,Gold,true);
        percent.TextAlign=ContentAlignment.MiddleRight;
        bar=Place(p,new Panel {BackColor=PanelColor},3,145,573,8);
        fill=Place(bar,new Panel {BackColor=Gold},0,0,0,8);
        Caption(p,"Дождись завершения установки.",2,177,550,32,10,Muted);
        p=pages[3];
        Caption(p,"Установка завершена",0,31,577,45,19,Color.White,true);
        Caption(p,"В меню «Пуск» в папке ECHO доступны плеер и ярлык «Удалить ECHO».",2,88,559,64,11,Muted);
        launch=Option(p,"Запустить ECHO",175,true);
        back=Btn(this,"Назад",34,401,110);cancel=Btn(this,"Отмена",343,401,113);
        next=Btn(this,"Далее",470,401,146,true);
        back.Click+=(o,e)=>ShowPage(0);
        cancel.Click+=(o,e)=>Close();
        next.Click+=(o,e)=>Advance();
        FormClosing+=(o,e)=>{if(running)e.Cancel=true;};
        AcceptButton=next;CancelButton=cancel;
        ShowPage(0);
        Shown+=(o,e)=>next.Focus();
        ResumeLayout(true);
    }

    static long Required() {
        using(var z=new ZipArchive(Payload(),ZipArchiveMode.Read))
            return z.Entries.Sum(e=>e.Length);
    }
    string SizeLabel() {
        return "Требуется на диске  ·  "+Math.Ceiling(Required()/1048576d)+" МБ";
    }
    void ShowPage(int index) {
        page=index;
        stage.Text=new[]{"1 из 3    /    Папка","2 из 3    /    Параметры","3 из 3    /    Установка","Готово"}[index];
        for(int i=0;i<4;i++)pages[i].Visible=i==index;
        back.Visible=index==1;cancel.Visible=index<2;
        next.Visible=index!=2;next.Enabled=true;
        next.Text=new[]{"Далее",existing?"Обновить":"Установить","","Готово"}[index];
        if(index==0)amount.Text=SizeLabel();
        if(index==1)summary.Text=SizeLabel();
        if(index==2)UpdateProgress(0,"Проверка папки");
    }
    void ChooseFolder() {
        using(var d=new FolderBrowserDialog{Description="Выбери папку для установки ECHO",ShowNewFolderButton=true}) {
            if(Directory.Exists(folder.Text))d.SelectedPath=folder.Text;
            if(d.ShowDialog(this)!=DialogResult.OK)return;
            string dest=d.SelectedPath;
            if(Directory.EnumerateFileSystemEntries(dest).Any()&&!File.Exists(Path.Combine(dest,"echo.managed")))
                dest=Path.Combine(dest,"ECHO");
            folder.Text=dest;
        }
    }
    static string Destination(string text) {
        var path=text.Trim();
        if(path.Length<4||path[1]!=':'||!Char.IsLetter(path[0])||path[2]!='\\'||path.Substring(2).Contains(":"))
            throw new IOException(@"Укажи полный путь к папке на диске, например D:\Apps\ECHO.");
        path=Path.GetFullPath(path).TrimEnd(new char[] { '\\' });
        if(path.Length<=3||File.Exists(path))throw new IOException("Выбери отдельную папку для ECHO.");
        return path;
    }
    void UpdateProgress(int value,string label) {
        detail.Text=label;
        percent.Text=value+" %";
        fill.Width=bar.ClientSize.Width*value/100;
    }
    void Advance() {
        try {
            if(page==0) {
                if(!existing)Root=Destination(folder.Text);
                CheckInstall();
                folder.Text=Root;
                ShowPage(1);
            } else if(page==1 && !running) {
                bool desk=desktop.Checked, profile=terminal.Checked;
                var drive=new DriveInfo(Path.GetPathRoot(Root));
                if(!existing && drive.AvailableFreeSpace<Required())throw new IOException("На диске недостаточно места.");
                var worker=new BackgroundWorker {WorkerReportsProgress=true};
                worker.DoWork+=(o,e)=>Install(desk,profile,(n,t)=>worker.ReportProgress(n,t));
                worker.ProgressChanged+=(o,e)=>UpdateProgress(e.ProgressPercentage,(string)e.UserState);
                worker.RunWorkerCompleted+=(o,e)=>{
                    running=false;worker.Dispose();
                    if(e.Error!=null) {
                        ShowPage(1);
                        MessageBox.Show(this,e.Error.Message,"Не удалось завершить установку",MessageBoxButtons.OK,MessageBoxIcon.Warning);
                    } else {ShowPage(3);next.Focus();}
                };
                ShowPage(2);running=true;
                worker.RunWorkerAsync();
            } else if(page==3) {
                if(launch.Checked) {
                    var path=Path.Combine(Root,Y+".exe");
                    var wt=Path.Combine(Local,"Microsoft","WindowsApps","wt.exe");
                    bool useWt=File.Exists(wt);
                    Process.Start(new ProcessStartInfo { FileName=useWt?wt:path,WorkingDirectory=Root,
                        Arguments=useWt?"-w new new-tab -d \""+Root+"\" \""+path+"\"":"",UseShellExecute=true });
                }
                Close();
            }
        } catch(Exception ex) {
            running=false;
            if(page==2)ShowPage(1);
            MessageBox.Show(this,ex.Message,"ECHO",MessageBoxButtons.OK,MessageBoxIcon.Warning);
        }
    }
}
