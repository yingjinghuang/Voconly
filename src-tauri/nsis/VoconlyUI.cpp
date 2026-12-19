// Voconly's interactive surface. NSIS still owns page transitions, validation,
// process checks, installation and the registry. No external UI runtime.
#define UNICODE
#define _UNICODE
#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0A00
#include <windows.h>
#include <objidl.h>
#include <shobjidl.h>
#include <shlwapi.h>
#include <commctrl.h>
#include <gdiplus.h>
#include <algorithm>
#include <cmath>
#include <string>
#include <vector>
#pragma comment(lib,"gdiplus.lib")
#pragma comment(lib,"user32.lib")
#pragma comment(lib,"shell32.lib")
#pragma comment(lib,"gdi32.lib")
#pragma comment(lib,"ole32.lib")
#pragma comment(lib,"shlwapi.lib")
#pragma comment(lib,"comctl32.lib")
#pragma comment(lib,"uuid.lib")

using namespace Gdiplus;
using std::wstring;
namespace {
// Standard NSIS Unicode plug-in stack. /NOUNLOAD keeps this module resident
// between pages. Controls are destroyed before the host leaves the GUI.
struct Entry { Entry *next; wchar_t value[1]; };
struct Stack {
    int length;
    Entry **top;
    wstring pop() {
        Entry *e=*top;
        if(!e) return {};
        wstring s(e->value);
        *top=e->next;
        GlobalFree(e);
        return s;
    }
    void push(const wstring &value) {
        auto *e=(Entry*)GlobalAlloc(GPTR,sizeof(Entry)+length*sizeof(wchar_t));
        if(!e) return;
        lstrcpynW(e->value,value.c_str(),length);
        e->next=*top;
        *top=e;
    }
};

constexpr int Width=752, Height=466, Split=276;
constexpr int Primary=8101, Browse=8102, Dismiss=8103, Minimize=8104,
              Check=8105, Secondary=8106, PathLabel=8107, Heading=8108,
              Version=8109, Description=8110, Location=8111, Progress=8112, BuildNumber=8113;
constexpr UINT_PTR Timer=712;
constexpr UINT RestoreFocus=WM_APP+71;
constexpr int WizardButtons[]={IDOK,IDCANCEL,3 /* NSIS Back */};
constexpr COLORREF Paper=RGB(251,252,252), Ink=RGB(19,36,39),
    Muted=RGB(83,102,105), Teal=RGB(0,104,89), Rust=RGB(161,54,49);
constexpr float Pi=3.14159265359f;
float clamp01(float x) {return std::clamp(x,0.f,1.f);}
Color blend(Color a,Color b,float t) {
    t=clamp01(t);
    auto f=[t](int x,int y){return BYTE(x+(y-x)*t+.5f);};
    return Color(f(a.GetR(),b.GetR()),f(a.GetG(),b.GetG()),f(a.GetB(),b.GetB()));
}
void capsule(Graphics &g,const RectF &r,float radius,Color fill,Color edge=Color(0,0,0,0)) {
    const float d=2*radius;
    GraphicsPath path;
    path.AddArc(r.X,r.Y,d,d,180.f,90.f);
    path.AddArc(r.GetRight()-d,r.Y,d,d,270.f,90.f);
    path.AddArc(r.GetRight()-d,r.GetBottom()-d,d,d,0.f,90.f);
    path.AddArc(r.X,r.GetBottom()-d,d,d,90.f,90.f);
    path.CloseFigure();
    SolidBrush brush(fill);
    g.FillPath(&brush,&path);
    if(edge.GetA()){ Pen pen(edge,1.f); g.DrawPath(&pen,&path); }
}
void stroke(Graphics &g,Color c,float width,float x,float y,float a,float b) {
    Pen p(c,width);
    p.SetStartCap(LineCapRound); p.SetEndCap(LineCapRound);
    g.DrawLine(&p,x,y,a,b);
}
void label(HDC dc,const wchar_t* s,RECT r,int size,int weight,COLORREF color,UINT align,bool zh=false) {
    HFONT font=CreateFontW(-size,0,0,0,weight,FALSE,FALSE,FALSE,DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,CLIP_DEFAULT_PRECIS,CLEARTYPE_QUALITY,DEFAULT_PITCH,
        zh?L"Microsoft YaHei UI":L"Segoe UI");
    auto old=SelectObject(dc,font);
    SetBkMode(dc,TRANSPARENT);
    SetTextColor(dc,color);
    DrawTextW(dc,s,-1,&r,DT_NOPREFIX|align);
    SelectObject(dc,old); DeleteObject(font);
}

// Draw the recording as a folded surface of fine lines. This is generated at
// display resolution and cached, including when moving between DPI settings.
void sound(Graphics &g) {
    g.SetClip(RectF(0,0,Split,Height));
    LinearGradientBrush base(PointF(0,0),PointF(0,Height+3),
        Color(7,28,37),Color(5,55,61));
    g.FillRectangle(&base,0,0,Split,Height);
    auto glow=[&](float x,float y,float r,Color center) {
        GraphicsPath p; p.AddEllipse(x-r,y-r,2*r,2*r);
        PathGradientBrush b(&p); b.SetCenterColor(center);
        Color clear(0,0,0,0); int n=1;
        b.SetSurroundColors(&clear,&n); g.FillPath(&b,&p);
    };
    glow(220,192,226,Color(155,0,167,143));
    glow(30,302,160,Color(85,26,138,182));
    for(int k=0;k<2;k++) {
        const int count=k==0?38:54;
        for(int i=0;i<count;i++) {
            float t=float(i)/(count-1);
            PointF points[147];
            for(int j=0;j<147;j++) {
                float x=j*2.f-6.f;
                float u=x/Split;
                float y;
                if(k==0) y=245+56*std::sin(5.5f*u+1.25f*t-2.2f)+t*53-13*u;
                else y=232-(91-38*t)*std::sin(6.6f*u-2.65f*t-2.48f)
                   -28*std::cos(10.2f*u-1.42f*t)+23*t;
                points[j]=PointF(x,y);
            }
            Color c=k==0 ? Color(55,98,208,238) :
                Color(BYTE(78+115*std::pow(1-t,4.f)),BYTE(95+110*(1-t)),255,BYTE(196+49*t));
            Pen pen(c,k==0?.58f:.82f);
            g.DrawLines(&pen,points,147);
        }
    }
    // Waveform logomark
    const float h[]={4,9,15,7,12,6};
    for(int i=0;i<6;i++) stroke(g,Color(135,255,209),3.35f,34+5.4f*i,51-h[i],34+5.4f*i,51+h[i]);
    for(int i=0;i<4;i++){
        SolidBrush mint(Color(156,211,206));
        g.FillRectangle(&mint,34+(i%2)*8,416+(i/2)*8,7,7);
    }
    g.ResetClip();
}

struct Surface {
    HWND host=nullptr, view=nullptr;
    ULONG_PTR token=0;
    HBITMAP image=nullptr;
    float scale=1;
    bool zh=false,checked=false,leaving=false;
    wstring mode,version,old,folder;
    std::vector<HWND> controls;
    int px(float n) const { return int(std::lround(n*scale)); }
    RECT rect(int x,int y,int w,int h) const { return {px(float(x)),px(float(y)),px(float(x+w)),px(float(y+h))}; }
    const wchar_t* tr(const wchar_t* en,const wchar_t* cn) const { return zh?cn:en; }
    bool busy() const { return mode==L"progress" || mode==L"removing"; }
    bool done() const { return mode==L"finish" || mode==L"removed"; }
    bool remove() const { return mode==L"remove" || mode==L"removing" || mode==L"removed"; }
    HWND get(int id) const {return GetDlgItem(view,id);}
    void add(int id,const wstring &name,int x,int y,int w,int h,bool button=false) {
        RECT r=rect(x,y,w,h);
        auto c=CreateWindowExW(0,button?L"BUTTON":L"STATIC",name.c_str(),
            WS_CHILD|WS_VISIBLE|(button?BS_OWNERDRAW|WS_TABSTOP:SS_OWNERDRAW),
            r.left,r.top,r.right-r.left,r.bottom-r.top,view,(HMENU)(INT_PTR)id,GetModuleHandleW(nullptr),nullptr);
        controls.push_back(c);
    }
    void background(HDC dc);
    void layout();
    void drawItem(const DRAWITEMSTRUCT &d);
    void fit();
    void choose();
    void command(int id);
    void release();
};
Surface ui;

void Surface::background(HDC dc) {
    if(image) DeleteObject(image);
    image=CreateCompatibleBitmap(dc,px(Width),px(Height));
    HDC off=CreateCompatibleDC(dc);
    auto prev=SelectObject(off,image);
    {
        Graphics g(off); g.SetSmoothingMode(SmoothingModeAntiAlias);
        g.Clear(Color(251,252,252));
        g.ScaleTransform(scale,scale);
        sound(g);
        if(!busy() && !done() && !remove()){
            capsule(g,RectF(318,253,392,51),10,Color(255,255,255),Color(217,226,225));
            Pen p(Color(77,106,105),1.45f);
            p.SetLineJoin(LineJoinRound);
            PointF f[]={{335,272},{341,272},{344,275},{353,275},{353,285},{335,285},{335,272}};
            g.DrawLines(&p,f,7);
            g.DrawLine(&p,335,277,353,277);
        }
        // Small state mark and eyebrow above the heading.
        if(done()) {
            SolidBrush color(Color(0,115,91));
            g.FillEllipse(&color,319,73,21,21);
            stroke(g,Color(255,255,255),1.9f,324,83,328,87);
            stroke(g,Color(255,255,255),1.9f,328,87,335,79);
        } else {
            const Color accent=remove()?Color(165,61,52):Color(2,118,98);
            for(int i=0;i<4;i++) {
                float v=i==0?3.f:i==1?9.f:i==2?5.f:7.f;
                stroke(g,accent,2.7f,321+5.f*i,83-v,321+5.f*i,83+v);
            }
        }
    }
    label(off,L"Voconly",rect(72,29,170,42),px(24),650,RGB(246,255,252),DT_SINGLELINE|DT_VCENTER);
    label(off,L"Windows x64",rect(57,408,106,30),px(13),500,RGB(199,226,224),DT_SINGLELINE|DT_VCENTER);
    SelectObject(off,prev);
    DeleteDC(off);
}

void Surface::layout() {
    for(auto c:controls) DestroyWindow(c);
    controls.clear();
    if(image) {DeleteObject(image); image=nullptr;}
    const bool update=mode==L"upgrade",repair=mode==L"repair";
    wstring eyebrow=tr(L"WINDOWS SETUP",L"安装向导"),title,desc,action;
    if(mode==L"install") {
        title=tr(L"Install Voconly",L"安装 Voconly");
        desc=tr(L"Speak into any app. Voconly turns your voice into text, with optional polishing.",
                L"在常用应用中直接语音输入。说完后自动转成文字，也可以按你的习惯润色。");
        action=tr(L"Install",L"立即安装");
    } else if(update || repair) {
        title=update?tr(L"Update Voconly",L"更新 Voconly"):tr(L"Repair Voconly",L"修复 Voconly");
        eyebrow=update ? old+L"    →    "+version : L"v"+version;
        desc=tr(L"Your shortcuts, vocabulary, settings and dictation history will be kept.",
                L"只替换程序文件。你的快捷键、个人词典、服务设置和听写历史都会保留。");
        action=update?tr(L"Update",L"立即更新"):tr(L"Repair",L"开始修复");
    } else if(mode==L"finish") {
        eyebrow=tr(L"READY",L"安装完成");
        title=tr(L"Voconly is ready",L"Voconly 已就绪");
        desc=tr(L"Press your shortcut once to start dictating and again to finish. Press Esc to cancel.",
                L"按一次快捷键开始录音，再按一次结束。\n录音时按 Esc 可取消。");
        action=tr(L"Open Voconly",L"打开 Voconly");
    } else if(mode==L"remove") {
        eyebrow=tr(L"UNINSTALL",L"卸载向导");
        title=tr(L"Remove Voconly?",L"卸载 Voconly？");
        desc=tr(L"Voconly and its shortcuts will be removed. Your personal data is kept by default.",
                L"将移除应用和快捷方式。默认保留个人数据，重新安装后仍可使用。");
        action=tr(L"Uninstall",L"卸载");
    } else if(mode==L"removed") {
        eyebrow=tr(L"COMPLETE",L"卸载完成"); title=tr(L"Voconly removed",L"已卸载 Voconly");
        desc=tr(L"The app and its shortcuts have been removed.",L"应用和快捷方式已移除。");
        action=tr(L"Close",L"关闭");
    } else {
        eyebrow=tr(L"IN PROGRESS",L"正在处理");
        title=remove()?tr(L"Removing Voconly",L"正在卸载 Voconly"):
            !old.empty() && old==version ? tr(L"Repairing Voconly",L"正在修复 Voconly"):
            !old.empty() ? tr(L"Updating Voconly",L"正在更新 Voconly"):tr(L"Installing Voconly",L"正在安装 Voconly");
        desc=remove()?tr(L"Removing application files and shortcuts.",L"正在移除应用文件和快捷方式。"):
            tr(L"Setting up the app for your Windows account.",L"正在为当前 Windows 账户配置应用。");
    }
    add(BuildNumber,L"v"+version,155,408,89,30);
    add(Version,eyebrow,346,66,356,34);
    add(Heading,title,317,102,400,53);
    add(Description,desc,319,162,389,62);
    if(busy()) {
        add(Progress,tr(L"Working",L"处理中"),319,263,390,16);
        SetTimer(view,Timer,30,nullptr);
    } else {
        KillTimer(view,Timer);
        add(Primary,action,mode==L"finish"?447:318,363,mode==L"finish"?263:392,54,true);
        if(!done()&&!remove()) {
            add(Location,tr(L"Installation folder",L"安装位置"),319,219,232,31);
            add(PathLabel,folder,365,258,330,41);
            if(mode==L"install")add(Browse,tr(L"Change folder",L"更改安装位置"),559,216,151,35,true);
        }
        if(mode==L"finish"||mode==L"remove") {
            add(Check,remove()?tr(L"Also delete my local Voconly data",L"同时删除本机上的 Voconly 个人数据"):
                tr(L"Create a desktop shortcut",L"创建桌面快捷方式"),318,220,393,40,true);
            if(remove())add(Location,tr(L"If selected, history, models, vocabulary and settings are permanently deleted.",
                L"勾选后将永久删除历史记录、模型、词典和设置，无法恢复。"),319,266,390,68);
        }
        if(mode==L"finish")add(Secondary,tr(L"Close",L"关闭"),318,363,118,54,true);
    }
    add(Minimize,tr(L"Minimize",L"最小化"),658,8,40,36,true);
    if(!busy())add(Dismiss,tr(L"Close",L"关闭"),702,8,40,36,true);
    SetWindowPos(view,HWND_TOP,0,0,px(Width),px(Height),SWP_NOACTIVATE|SWP_SHOWWINDOW);
    RedrawWindow(view,nullptr,nullptr,RDW_INVALIDATE|RDW_ALLCHILDREN|RDW_UPDATENOW);
    SetFocus(get(busy()?Minimize:remove()?Dismiss:Primary));
}

void Surface::drawItem(const DRAWITEMSTRUCT &d) {
    int id=int(d.CtlID);
    if(id==BuildNumber) {
        if(!image)background(d.hDC);
        auto off=CreateCompatibleDC(d.hDC);
        auto prev=SelectObject(off,image);
        BitBlt(d.hDC,0,0,d.rcItem.right,d.rcItem.bottom,off,px(155),px(408),SRCCOPY);
        SelectObject(off,prev);DeleteDC(off);
        label(d.hDC,(L"v"+version).c_str(),d.rcItem,px(13),500,RGB(199,226,224),DT_SINGLELINE|DT_VCENTER|DT_RIGHT);
        return;
    }
    wchar_t text[2048]={};
    GetWindowTextW(d.hwndItem,text,2048);
    bool focus=(d.itemState&ODS_FOCUS)&&!(d.itemState&ODS_NOFOCUSRECT);
    bool down=(d.itemState&ODS_SELECTED)!=0;
    POINT pt; GetCursorPos(&pt); ScreenToClient(d.hwndItem,&pt);
    bool hover=PtInRect(&d.rcItem,pt)!=0;
    auto dc=d.hDC;
    RECT r=d.rcItem;
    float w=(r.right-r.left)/scale, h=(r.bottom-r.top)/scale;
    COLORREF fg=Ink;
    int size=15,weight=400;
    UINT format=DT_SINGLELINE|DT_VCENTER|DT_END_ELLIPSIS;
    {
        Graphics g(dc);
        g.SetSmoothingMode(SmoothingModeAntiAlias);
        g.Clear(id==PathLabel?Color(255,255,255):Color(251,252,252));
        g.ScaleTransform(scale,scale);
        if(id==Primary||id==Secondary) {
            Color fill=id==Secondary?Color(232,239,238):remove()?Color(169,65,56):Color(0,112,96);
            if(hover||down)fill=blend(fill,Color(0,25,30),down?.24f:.11f);
            capsule(g,RectF(1,1,w-2,h-2),11,fill);
            size=16; weight=600; fg=id==Primary?RGB(255,255,255):Ink; format|=DT_CENTER;
            if(id==Primary&&!remove()){
                float x=w-25,y=h/2;
                stroke(g,Color(255,255,255),1.7f,x-10,y,x+5,y);
                stroke(g,Color(255,255,255),1.7f,x,y-5,x+5,y);
                stroke(g,Color(255,255,255),1.7f,x,y+5,x+5,y);
            }
        } else if(id==Minimize||id==Dismiss) {
            if(hover||down) capsule(g,RectF(1,1,w-2,h-2),8,id==Dismiss?Color(184,52,52):Color(228,236,235));
            Color line=(hover||down)&&id==Dismiss ?Color(255,255,255):Color(56,76,80);
            if(id==Minimize) stroke(g,line,1.4f,14,18,26,18);
            else {stroke(g,line,1.45f,15,13,25,23);stroke(g,line,1.45f,15,23,25,13);}
            text[0]=0;
        } else if(id==Check) {
            Color accent=remove()?Color(169,65,56):Color(0,112,96);
            capsule(g,RectF(2,11,18,18),4,checked?accent:Color(255,255,255),
                checked||hover?accent:Color(146,164,166));
            if(checked){
                stroke(g,Color(255,255,255),1.9f,6,20,10,24);stroke(g,Color(255,255,255),1.9f,10,24,16,16);
            }
            r.left+=px(31);size=14;
        } else if(id==Progress) {
            capsule(g,RectF(0,4,w,8),4,Color(216,232,229));
            float u=(GetTickCount64()%1850)/1850.f;
            float x=(w-108)*(.5f-.5f*std::cos(u*2*Pi));
            capsule(g,RectF(x,4,108,8),4,Color(0,124,104));
            text[0]=0;
        } else if(id==Heading) {size=zh?30:33;weight=650;}
        else if(id==Version){size=zh?14:13;weight=600;fg=remove()?Rust:Teal;}
        else if(id==Description){size=zh?15:16;fg=Muted;format=DT_WORDBREAK;}
        else if(id==Location){
            size=14;weight=600;
            if(remove()){format=DT_WORDBREAK;fg=Rust;weight=400;}
        }
        else if(id==PathLabel){size=14;fg=Muted;format=DT_SINGLELINE|DT_VCENTER|DT_PATH_ELLIPSIS;}
        else if(id==Browse){size=14;weight=600;fg=hover?RGB(0,58,51):Teal;format|=DT_RIGHT;r.right-=px(2);}
    }
    if(*text)label(dc,text,r,px(float(size)),weight,fg,format,zh);
    if(focus){InflateRect(&r,-px(4),-px(4)); DrawFocusRect(dc,&r);}
}
void Surface::choose(){
    IFileOpenDialog *dialog=nullptr;
    HRESULT init=CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED);
    HRESULT hr=CoCreateInstance(CLSID_FileOpenDialog,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&dialog));
    if(SUCCEEDED(hr)) {
        DWORD flags=0;
        dialog->GetOptions(&flags);
        dialog->SetOptions(flags|FOS_PICKFOLDERS|FOS_FORCEFILESYSTEM|FOS_PATHMUSTEXIST|FOS_DONTADDTORECENT);
        dialog->SetTitle(tr(L"Choose a location for the Voconly folder",L"选择 Voconly 文件夹的存放位置"));
        IShellItem* item=nullptr;
        if(SUCCEEDED(SHCreateItemFromParsingName(folder.c_str(),nullptr,IID_PPV_ARGS(&item)))) {
            dialog->SetFolder(item); item->Release();item=nullptr;
        }
        hr=dialog->Show(host);
        if(SUCCEEDED(hr)) hr=dialog->GetResult(&item);
        if(SUCCEEDED(hr)) {
            PWSTR path=nullptr;
            hr=item->GetDisplayName(SIGDN_FILESYSPATH,&path);
            if(SUCCEEDED(hr)) {
                wstring selected(path); CoTaskMemFree(path);
                if(_wcsicmp(PathFindFileNameW(selected.c_str()),L"Voconly")!=0) {
                    if(selected.back()!=L'\\') selected+=L'\\';
                    selected+=L"Voconly";
                }
                if(selected.size()<215) {
                    folder=selected;
                    SetWindowTextW(get(PathLabel),folder.c_str());
                    InvalidateRect(get(PathLabel),nullptr,TRUE);
                } else hr=HRESULT_FROM_WIN32(ERROR_FILENAME_EXCED_RANGE);
            }
            item->Release();
        }
        dialog->Release();
    }
    if(SUCCEEDED(init)) CoUninitialize();
    if(FAILED(hr)&&hr!=HRESULT_FROM_WIN32(ERROR_CANCELLED))
        MessageBoxW(host,tr(L"Choose another location with a shorter path.",L"请选择路径较短的其他位置。"),L"Voconly",MB_OK|MB_ICONWARNING);
}

void Surface::command(int id) {
    if(id==Minimize){ShowWindow(host,SW_MINIMIZE);return;}
    if(busy()||leaving)return;
    if(id==Browse) {choose();return;}
    if(id==Check) {
        checked=!checked;
        SendMessageW(get(Check),BM_SETCHECK,checked?BST_CHECKED:BST_UNCHECKED,0);
        InvalidateRect(get(Check),nullptr,TRUE); return;
    }
    if(id==Dismiss&&!done()) {PostMessageW(host,WM_COMMAND,IDCANCEL,0);return;}
    if(id!=Primary&&id!=Secondary&&id!=Dismiss)return;
    leaving=true;
    SetPropW(view,L"Launch",HANDLE(INT_PTR(id==Primary && mode==L"finish")));
    PostMessageW(host,WM_COMMAND,IDOK,LPARAM(GetDlgItem(host,IDOK)));
}

LRESULT CALLBACK mouseProc(HWND hwnd,UINT m,WPARAM wp,LPARAM lp,UINT_PTR,DWORD_PTR){
    if(m==WM_MOUSEMOVE && !GetPropW(hwnd,L"Hover")) {
        TRACKMOUSEEVENT t{sizeof(t),TME_LEAVE,hwnd,0};TrackMouseEvent(&t);
        SetPropW(hwnd,L"Hover",HANDLE(1));InvalidateRect(hwnd,nullptr,FALSE);
    } else if(m==WM_MOUSELEAVE){
        RemovePropW(hwnd,L"Hover");InvalidateRect(hwnd,nullptr,FALSE);
    } else if(m==WM_SETCURSOR){
        SetCursor(LoadCursor(nullptr,IDC_HAND));return TRUE;
    } else if(m==WM_KEYDOWN && wp==VK_RETURN) {
        ui.command(GetDlgCtrlID(hwnd));return 0;
    } else if(m==WM_NCDESTROY){
        RemovePropW(hwnd,L"Hover");RemoveWindowSubclass(hwnd,mouseProc,1);
    }
    return DefSubclassProc(hwnd,m,wp,lp);
}

// NSIS re-shows and focuses its own buttons during page changes. Keep
// their IDs and enabled state for the engine, but never let them paint
// or enter the tab order while the custom surface owns navigation.
LRESULT CALLBACK wizardButtonProc(HWND hwnd,UINT m,WPARAM wp,LPARAM lp,UINT_PTR,DWORD_PTR){
    if(m==WM_WINDOWPOSCHANGING) {
        reinterpret_cast<WINDOWPOS*>(lp)->flags&=~SWP_SHOWWINDOW;
    } else if(m==WM_STYLECHANGING && int(wp)==GWL_STYLE) {
        reinterpret_cast<STYLESTRUCT*>(lp)->styleNew&=~(WS_VISIBLE|WS_TABSTOP);
    } else if(m==WM_WINDOWPOSCHANGED && (GetWindowLongW(hwnd,GWL_STYLE)&WS_VISIBLE)) {
        // Also cover SetWindowPos with SWP_NOSENDCHANGING.
        ShowWindow(hwnd,SW_HIDE);
    } else if(m==WM_SETFOCUS) {
        PostMessageW(ui.view,RestoreFocus,WPARAM(hwnd),0);
    } else if(m==WM_NCDESTROY) {
        RemoveWindowSubclass(hwnd,wizardButtonProc,1);
    }
    return DefSubclassProc(hwnd,m,wp,lp);
}

void restoreWizardButtons(HWND host) {
    for(int id:WizardButtons) {
        HWND button=GetDlgItem(host,id);
        DWORD_PTR original=0;
        if(!GetWindowSubclass(button,wizardButtonProc,1,&original))continue;
        RemoveWindowSubclass(button,wizardButtonProc,1);
        if(original&WS_TABSTOP)SetWindowLongW(button,GWL_STYLE,GetWindowLongW(button,GWL_STYLE)|WS_TABSTOP);
        if(id==IDCANCEL || (original&WS_VISIBLE))ShowWindow(button,SW_SHOWNA);
    }
}

LRESULT CALLBACK surfaceProc(HWND hwnd,UINT m,WPARAM wp,LPARAM lp,UINT_PTR,DWORD_PTR){
    switch(m){
    case RestoreFocus:
        if(GetFocus()==HWND(wp) && IsWindowVisible(hwnd))
            SetFocus(ui.get(ui.busy()?Minimize:ui.remove()?Dismiss:Primary));
        return 0;
    case WM_ERASEBKGND:return TRUE;
    case WM_PRINTCLIENT:
    case WM_PAINT:{
        PAINTSTRUCT ps{};
        auto dc=m==WM_PAINT?BeginPaint(hwnd,&ps):HDC(wp);
        if(!ui.image)ui.background(dc);
        HDC off=CreateCompatibleDC(dc);
        auto prev=SelectObject(off,ui.image);
        BitBlt(dc,0,0,ui.px(Width),ui.px(Height),off,0,0,SRCCOPY);
        SelectObject(off,prev);DeleteDC(off);
        if(m==WM_PAINT) EndPaint(hwnd,&ps);
        return 0;
    }
    case WM_DRAWITEM:
        ui.drawItem(*reinterpret_cast<DRAWITEMSTRUCT*>(lp));return TRUE;
    case WM_PARENTNOTIFY:
        if(LOWORD(wp)==WM_CREATE&&(GetWindowLongW(HWND(lp),GWL_STYLE)&WS_TABSTOP))
            SetWindowSubclass(HWND(lp),mouseProc,1,0);
        break;
    case WM_COMMAND:
        if(HIWORD(wp)==BN_CLICKED)ui.command(LOWORD(wp));
        return 0;
    case WM_LBUTTONDOWN:
        ReleaseCapture();
        SendMessageW(ui.host,WM_NCLBUTTONDOWN,HTCAPTION,GetMessagePos());return 0;
    case WM_TIMER:
        if(wp==Timer&&ui.get(Progress)){
            // On a failed extraction NSIS stays on its details page with
            // Cancel enabled. Never leave an animated layer over the error.
            if(IsWindowEnabled(GetDlgItem(ui.host,IDCANCEL))&&!IsWindowEnabled(GetDlgItem(ui.host,IDOK))) {
                KillTimer(hwnd,Timer);
                ShowWindow(hwnd,SW_HIDE);
                restoreWizardButtons(ui.host);
                SetFocus(GetDlgItem(ui.host,IDCANCEL));
                return 0;
            }
            InvalidateRect(ui.get(Progress),nullptr,FALSE);
        }
        return 0;
    case WM_NCDESTROY:
        RemovePropW(hwnd,L"Launch");RemoveWindowSubclass(hwnd,surfaceProc,1);break;
    }
    return DefSubclassProc(hwnd,m,wp,lp);
}

void Surface::fit(){
    RECT r;GetWindowRect(host,&r);
    MONITORINFO mon{sizeof(mon)};
    GetMonitorInfoW(MonitorFromWindow(host,MONITOR_DEFAULTTONEAREST),&mon);
    RECT work=mon.rcWork;
    const int mw=work.right-work.left,mh=work.bottom-work.top;
    scale=std::min({GetDpiForWindow(host)/96.f,(mw-12.f)/Width,(mh-12.f)/Height});
    int w=px(Width),h=px(Height);
    int x=std::clamp(int((r.left+r.right-w)/2),int(work.left),int(work.right)-w);
    int y=std::clamp(int((r.top+r.bottom-h)/2),int(work.top),int(work.bottom)-h);
    SetWindowPos(host,nullptr,x,y,w,h,SWP_NOZORDER|SWP_NOACTIVATE|SWP_FRAMECHANGED);
    auto region=CreateRoundRectRgn(0,0,w+1,h+1,px(25),px(25));
    if(!SetWindowRgn(host,region,TRUE))DeleteObject(region);
}
void Surface::release() {
    if(IsWindow(view))DestroyWindow(view);
    view=nullptr;
    if(image) DeleteObject(image);
    image=nullptr;
    if(token)GdiplusShutdown(token);
    token=0;
}

LRESULT CALLBACK hostProc(HWND hwnd,UINT m,WPARAM wp,LPARAM lp,UINT_PTR,DWORD_PTR){
    if(m==WM_DPICHANGED && (GetWindowLongW(ui.view,GWL_STYLE)&WS_VISIBLE)){
        LRESULT r=DefSubclassProc(hwnd,m,wp,lp);ui.fit();ui.layout();return r;
    }
    if(m==WM_CLOSE&&ui.done()){ui.command(Dismiss);return 0;}
    if(m==WM_COMMAND&&LOWORD(wp)==IDOK&&!ui.leaving&&!ui.busy()){
        auto id=GetDlgCtrlID(GetFocus());
        ui.command(id>=Primary&&id<=Secondary?id:ui.remove()?Dismiss:Primary);
        return 0;
    }
    if(m==WM_COMMAND&&LOWORD(wp)==IDCANCEL&&ui.done()&&!ui.leaving){
        ui.command(Dismiss);return 0;
    }
    if(m==WM_NCDESTROY){
        RemoveWindowSubclass(hwnd,hostProc,1);ui.release();
    }
    return DefSubclassProc(hwnd,m,wp,lp);
}

bool attach(HWND parent){
    if(ui.view) return true;
    HIGHCONTRASTW hc{sizeof(hc)};
    if(SystemParametersInfoW(SPI_GETHIGHCONTRAST,sizeof(hc),&hc,0)&&(hc.dwFlags&HCF_HIGHCONTRASTON))return false;
    GdiplusStartupInput input;
    if(GdiplusStartup(&ui.token,&input,nullptr)!=Ok) return false;
    ui.host=parent;
    ui.view=CreateWindowExW(WS_EX_CONTROLPARENT,L"STATIC",L"",WS_CHILD|WS_CLIPCHILDREN|WS_CLIPSIBLINGS,
        0,0,0,0,parent,(HMENU)8100,GetModuleHandleW(nullptr),nullptr);
    if(!ui.view||!SetWindowSubclass(ui.view,surfaceProc,1,0)||!SetWindowSubclass(parent,hostProc,1,0)){
        ui.release();return false;
    }
    for(int id:WizardButtons) {
        HWND button=GetDlgItem(parent,id);
        LONG original=GetWindowLongW(button,GWL_STYLE);
        if(!button || !SetWindowSubclass(button,wizardButtonProc,1,DWORD_PTR(original))) {
            restoreWizardButtons(parent);
            RemoveWindowSubclass(parent,hostProc,1);
            ui.release();return false;
        }
        ShowWindow(button,SW_HIDE);
        SetWindowLongW(button,GWL_STYLE,original&~(WS_VISIBLE|WS_TABSTOP));
    }
    LONG style=GetWindowLongW(parent,GWL_STYLE);
    SetWindowLongW(parent,GWL_STYLE,(style&~(WS_CAPTION|WS_THICKFRAME|WS_MAXIMIZEBOX))|WS_POPUP|WS_MINIMIZEBOX|WS_CLIPCHILDREN);
    SetWindowLongW(parent,GWL_EXSTYLE,GetWindowLongW(parent,GWL_EXSTYLE)&~(WS_EX_DLGMODALFRAME|WS_EX_CLIENTEDGE|WS_EX_WINDOWEDGE));
    ui.fit();
    return true;
}
} // namespace

// NSIS converts arguments to its stack in call order. Export undecorated
// names for the 32-bit Unicode plug-in loader.
#pragma comment(linker,"/EXPORT:Page=_Page")
#pragma comment(linker,"/EXPORT:Read=_Read")
#define PLUGIN(name) extern "C" void __cdecl name(HWND parent,int length,wchar_t*,Entry **top,void*)
PLUGIN(Page) {
    Stack s{length,top};
    ui.mode=s.pop();
    ui.zh=s.pop()==L"2052";
    ui.version=s.pop();ui.old=s.pop();ui.folder=s.pop();
    if(!attach(parent)){s.push(L"0");return;}
    ui.leaving=false;
    ui.checked=false;
    RemovePropW(ui.view,L"Launch");
    ui.layout();
    s.push(L"1");
}
PLUGIN(Read) {
    (void)parent;
    Stack s{length,top};
    s.push(GetPropW(ui.view,L"Launch")?L"1":L"0");
    s.push(ui.checked?L"1":L"0");
    s.push(ui.folder);
}
