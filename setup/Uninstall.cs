using System;
using System.IO;
using System.Drawing;
using System.ComponentModel;
using System.Windows.Forms;

internal sealed class UninstallWindow : Form {
    readonly Color yellow=Color.FromArgb(255,215,56), muted=Color.FromArgb(185,188,198);
    readonly TextBox path=new TextBox();
    readonly CheckBox cache=new CheckBox();
    readonly ProgressBar bar=new ProgressBar();
    readonly Label state;
    readonly Button remove,cancel,browse;
    readonly Removal engine;
    bool busy;
    T Place<T>(T c,int x,int y,int w,int h) where T:Control {
        c.SetBounds(x,y,w,h);
        Controls.Add(c);
        return c;
    }
    Label Note(string text,int x,int y,int w,int h,float size,Color color,bool bold=false) {
        return Place(new Label {Text=text,ForeColor=color,Font=new Font("Segoe UI",size,bold?FontStyle.Bold:FontStyle.Regular),UseMnemonic=false},x,y,w,h);
    }
    Button ActionButton(string name,int x,int y,int w,bool primary=false){
        var b=new Button{Text=name,FlatStyle=FlatStyle.Flat,BackColor=primary?yellow:Color.FromArgb(43,45,51),
            ForeColor=primary?Color.Black:Color.White,Cursor=Cursors.Hand,Font=new Font("Segoe UI",10,FontStyle.Bold)};
        b.FlatAppearance.BorderSize=0;
        return Place(b,x,y,w,42);
    }
    internal UninstallWindow():this(new Removal(new EchoPaths())){}
    internal UninstallWindow(Removal action) {
        engine=action;
        Text="Удаление ECHO";
        Icon=System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        Font=new Font("Segoe UI",10);
        AutoScaleDimensions=new SizeF(96,96);
        AutoScaleMode=AutoScaleMode.Dpi;
        ClientSize=new Size(650,430);
        BackColor=Color.FromArgb(18,19,23);
        ForeColor=Color.White;
        FormBorderStyle=FormBorderStyle.FixedDialog;
        StartPosition=FormStartPosition.CenterScreen;
        MaximizeBox=false;
        Note(">_  ECHO",30,20,280,32,15,yellow,true);
        Note("Удалить плеер с компьютера?",30,67,595,46,19,Color.White,true);
        Note("Музыка, вход в Яндекс, настройки и история сохранятся.",32,118,595,35,11,muted);
        path.ReadOnly=true;
        path.BackColor=Color.FromArgb(31,32,37);path.ForeColor=Color.White;
        path.BorderStyle=BorderStyle.FixedSingle;
        path.Text=engine.InitialPath();
        Place(path,34,168,470,30);
        browse=ActionButton("Папка…",514,159,102);
        browse.Click+=(s,e)=>{
            using(var dialog=new FolderBrowserDialog{Description="Выбери папку с ECHO.exe",ShowNewFolderButton=false,SelectedPath=path.Text})
                if(dialog.ShowDialog(this)==DialogResult.OK)path.Text=dialog.SelectedPath;
        };
        cache.Text="Также очистить общий кэш каталога, текстов и индекс файлов";
        Place(cache,33,214,594,31);
        Note("При следующем запуске ECHO создаст эти данные заново.",52,247,563,30,9,muted);
        bar.Visible=false;
        Place(bar,34,283,582,6);
        state=Note(path.Text==""?"Выбери папку, где находится ECHO.exe.":"Перед удалением закрой ECHO через Q.",32,298,585,54,10,yellow);
        path.TextChanged+=(s,e)=>state.Text="Перед удалением закрой ECHO через Q.";
        cancel=ActionButton("Отмена",294,360,127);
        cancel.Click+=(s,e)=>Close();
        CancelButton=cancel;
        ActiveControl=cancel;
        remove=ActionButton("Удалить ECHO",434,360,182,true);
        remove.Click+=(s,e)=>StartRemoval();
        FormClosing+=(s,e)=>e.Cancel=busy;
    }
    void StartRemoval() {
        string dir=path.Text;
        bool clean=cache.Checked;
        busy=true;
        remove.Enabled=cancel.Enabled=browse.Enabled=cache.Enabled=false;
        bar.Value=0;bar.Visible=true;
        state.Text="Проверка папки ECHO…";
        var worker=new BackgroundWorker{WorkerReportsProgress=true};
        worker.DoWork+=(s,e)=>e.Result=engine.Run(dir,clean,(n,t)=>worker.ReportProgress(n,t));
        worker.ProgressChanged+=(s,e)=>{bar.Value=e.ProgressPercentage;state.Text=(string)e.UserState;};
        worker.RunWorkerCompleted+=(s,e)=>{
            busy=false;cancel.Enabled=true;
            worker.Dispose();
            if(e.Error!=null) {
                bar.Visible=false;
                remove.Enabled=browse.Enabled=cache.Enabled=true;
                state.Text="Удаление не завершено.";
                MessageBox.Show(this,e.Error.Message,Text,MessageBoxButtons.OK,MessageBoxIcon.Warning);
                return;
            }
            remove.Visible=false;
            cancel.Left=remove.Right-cancel.Width;
            cancel.Text="Готово";
            state.Text="ECHO удалён. "+(string)e.Result;
            cancel.Focus();
        };
        worker.RunWorkerAsync();
    }
#if REMOVER
    [STAThread] static int Main() {
        try {
            Environment.CurrentDirectory=Path.GetTempPath();
            Application.EnableVisualStyles();
            Application.Run(new UninstallWindow());
            return 0;
        }catch(Exception e){MessageBox.Show(e.Message,"Удаление ECHO",MessageBoxButtons.OK,MessageBoxIcon.Warning);return 1;}
    }
#endif
}
