package dev.prismaemu.linux;

import android.content.Context;
import android.graphics.RectF;
import android.opengl.GLSurfaceView;
import android.os.SystemClock;
import android.view.*;
import android.view.inputmethod.*;
import java.io.*;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.util.function.Consumer;
import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

import static android.opengl.GLES30.*;

final class Screen extends GLSurfaceView implements GLSurfaceView.Renderer {
    final int stride,rows,initialW,initialH;
    private final boolean automatic;
    private int W,H;
    private final Runnable resize=()->resizeGuest();

    static android.graphics.Point displaySize(Context context) {
        android.graphics.Point size=new android.graphics.Point();
        context.getSystemService(WindowManager.class).getDefaultDisplay().getRealSize(size);
        return size;
    }

    private void resizeGuest() {
        if(!closed && automatic) input.accept("size "+W+" "+H);
    }
    private final Consumer<String> input;
    private final Object lock=new Object();
    private final RectF box=new RectF();
    private final ByteBuffer pixels;
    private FileChannel source;
    private int offset;
    private volatile boolean closed;
    private volatile long activeUntil;
    private long last;
    private int fingerprint;
    private volatile long motionUntil;
    private int program, texture;
    private boolean loaded;
    private IOException failure;
    private float startX,startY;
    private boolean dragging,secondary,scrolling;
    private float lastScroll;

    Screen(Context context,Consumer<String> input) {
        super(context);
        int mode=context.getSharedPreferences("display",0).getInt("mode",0);
        android.graphics.Point size=displaySize(context);
        automatic=mode==0 && new File(context.getFilesDir(),"parrot/usr/bin/xrandr").isFile();
        // Keep a single Xvfb backing store through rotation and IME resizes.
        int edge=Math.min(4096,Math.max(size.x,size.y));
        stride=automatic?edge:(mode==2?1280:1920);
        rows=automatic?edge:(mode==2?800:1200);
        initialW=W=automatic?Math.min(edge,size.x):stride;
        initialH=H=automatic?Math.min(edge,size.y):rows;
        pixels=ByteBuffer.allocateDirect(stride*rows*4);
        this.input=input;
        setContentDescription("Escritorio de Parrot");
        setEGLContextClientVersion(3);
        setRenderer(this);
        setRenderMode(RENDERMODE_WHEN_DIRTY);
        setFocusableInTouchMode(true);
    }

    private final Choreographer.FrameCallback tick=new Choreographer.FrameCallback() {
        @Override public void doFrame(long now) {
            if(closed) return;
            boolean active=SystemClock.uptimeMillis()<Math.max(activeUntil,motionUntil);
            if(now-last>=15_000_000L) {
                requestRender();
                last=now;
            }
            Choreographer.getInstance().postFrameCallbackDelayed(this,active?0:90);
        }
    };

    void wake() {
        long now=SystemClock.uptimeMillis();
        if(now>=activeUntil && !closed) {
            Choreographer.getInstance().removeFrameCallback(tick);
            Choreographer.getInstance().postFrameCallback(tick);
        }
        activeUntil=now+1200;
    }

    @Override public void onResume() {
        super.onResume();
        wake();
        activeUntil=SystemClock.uptimeMillis()+5000;
    }

    @Override public void onPause() {
        Choreographer.getInstance().removeFrameCallback(tick);
        activeUntil=0;
        super.onPause();
    }

    void close() {
        closed=true;
        removeCallbacks(resize);
        post(()->Choreographer.getInstance().removeFrameCallback(tick));
        synchronized(lock) { source=null; }
    }

    private static int shader(int kind,String code) {
        int id=glCreateShader(kind);
        glShaderSource(id,"#version 300 es\n"+code);
        glCompileShader(id);
        return id;
    }

    @Override public void onSurfaceCreated(GL10 unused,EGLConfig config) {
        int vertex=shader(GL_VERTEX_SHADER,
            "out vec2 uv; void main(){vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);"+
            "uv=vec2(p.x,1.-p.y);gl_Position=vec4(2.*p-1.,0.,1.);}");
        int fragment=shader(GL_FRAGMENT_SHADER,
            "precision highp float; in vec2 uv; uniform sampler2D frame; uniform vec2 extent; out vec4 color;"+
            "void main(){color=vec4(texture(frame,uv*extent).bgr,1.);}");
        program=glCreateProgram();
        glAttachShader(program,vertex);
        glAttachShader(program,fragment);
        glLinkProgram(program);
        glDeleteShader(vertex);
        glDeleteShader(fragment);
        int[] ids=new int[1];
        glGetProgramiv(program,GL_LINK_STATUS,ids,0);
        if(ids[0]==0) {
            synchronized(lock) {failure=new IOException("Error al iniciar OpenGL ES");}
            return;
        }
        glUseProgram(program);
        glGenTextures(1,ids,0);
        texture=ids[0];
        glBindTexture(GL_TEXTURE_2D,texture);
        glTexStorage2D(GL_TEXTURE_2D,1,GL_RGBA8,stride,rows);
        glPixelStorei(GL_UNPACK_ROW_LENGTH,stride);
        glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_LINEAR);
        glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_LINEAR);
        glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);
        glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
        loaded=false;
    }

    Runnable firstFrame;
    private int viewWidth,viewHeight;

    @Override public void onSurfaceChanged(GL10 unused,int width,int height) {
        viewWidth=automatic?Math.min(width,stride):initialW;
        viewHeight=automatic?Math.min(height,rows):initialH;
        glUniform2f(glGetUniformLocation(program,"extent"),
            viewWidth/(float)stride,viewHeight/(float)rows);
        int W=viewWidth,H=viewHeight;
        float scale=Math.min(width/(float)W,height/(float)H);
        int w=Math.round(W*scale),h=Math.round(H*scale);
        glViewport((width-w)/2,(height-h)/2,w,h);
    }

    @Override protected void onSizeChanged(int w,int h,int oldW,int oldH) {
        super.onSizeChanged(w,h,oldW,oldH);
        if(w<=0 || h<=0) return;
        if(automatic) {
            W=Math.min(w,stride);
            H=Math.min(h,rows);
            removeCallbacks(resize);
            postDelayed(resize,160);
        }
        float scale=Math.min(w/(float)W,h/(float)H);
        box.set(0,0,W*scale,H*scale);
        box.offset((w-box.width())/2,(h-box.height())/2);
    }

    @Override public void onDrawFrame(GL10 unused) {
        glClear(GL_COLOR_BUFFER_BIT);
        synchronized(lock) {
            if(source==null || failure!=null || closed) return;
            pixels.clear();
            pixels.limit(viewHeight*stride*4);
            try {
                while(pixels.hasRemaining()) {
                    if(source.read(pixels,offset+pixels.position())<=0)
                        throw new EOFException("Se perdió la pantalla");
                }
            } catch(IOException e) {failure=e;return;}
        }
        pixels.flip();
        // Keep video and autonomous animations responsive after the last gesture.
        int hash=1;
        int color=0;
        for(int i=0;i<pixels.limit();i+=4092) {
            int sample=pixels.getInt(i);
            hash=31*hash+sample;
            color|=sample;
        }
        if(hash!=fingerprint) motionUntil=SystemClock.uptimeMillis()+300;
        fingerprint=hash;
        glTexSubImage2D(GL_TEXTURE_2D,0,0,0,viewWidth,viewHeight,GL_RGBA,GL_UNSIGNED_BYTE,pixels);
        glDrawArrays(GL_TRIANGLES,0,3);
        if(!loaded && (color & 0xffffff00)!=0) {
            loaded=true;
            post(()->{
                setContentDescription("Escritorio de Parrot activo");
                if(firstFrame!=null)firstFrame.run();
            });
        }
    }

    void render(File file,Process process) throws IOException,InterruptedException {
        int size=stride*rows*4;
        long until=SystemClock.uptimeMillis()+30000;
        while(!closed && process.isAlive() && file.length()<size+100) {
            if(SystemClock.uptimeMillis()>until) throw new IOException("Xvfb no respondió");
            Thread.sleep(60);
        }
        if(closed || !process.isAlive()) return;
        try(RandomAccessFile fd=new RandomAccessFile(file,"r")) {
            byte[] header=new byte[100];
            fd.readFully(header);
            ByteBuffer xwd=ByteBuffer.wrap(header);
            long start=xwd.getInt(0)+12L*xwd.getInt(76);
            if(xwd.getInt(4)!=7 || xwd.getInt(16)!=stride || xwd.getInt(20)!=rows ||
               xwd.getInt(44)!=32 || xwd.getInt(48)!=stride*4 ||
               start<100 || start>65536 || fd.length()<start+size)
                throw new IOException("Formato de pantalla XWD incompatible");
            synchronized(lock) {
                if(closed) return;
                offset=(int)start;
                source=fd.getChannel();
            }
            try {
                while(!closed && process.isAlive()) {
                    synchronized(lock) {if(failure!=null) throw failure;}
                    Thread.sleep(150);
                }
            } finally {synchronized(lock) {source=null;}}
        }
    }

    @Override public boolean onCheckIsTextEditor() {return true;}

    @Override public InputConnection onCreateInputConnection(EditorInfo info) {
        info.inputType=android.text.InputType.TYPE_CLASS_TEXT |
            android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS |
            android.text.InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD;
        info.imeOptions=EditorInfo.IME_ACTION_NONE|EditorInfo.IME_FLAG_NO_EXTRACT_UI;
        return new BaseInputConnection(this,false) {
            @Override public boolean commitText(CharSequence s,int pos) {
                String[] lines=s.toString().replace("\r","").split("\n",-1);
                for(int i=0;i<lines.length;i++) {
                    if(i>0) input.accept("key Return");
                    if(!lines[i].isEmpty()) input.accept("text "+lines[i]);
                }
                return true;
            }
            @Override public boolean deleteSurroundingText(int before,int after) {
                for(int i=0;i<Math.min(before,64);i++) input.accept("key BackSpace");
                for(int i=0;i<Math.min(after,64);i++) input.accept("key Delete");
                return true;
            }
            @Override public boolean performEditorAction(int action) {
                input.accept("key Return");
                return true;
            }
        };
    }

    private String point(float x,float y) {
        int px=(int)((x-box.left)*W/box.width()),py=(int)((y-box.top)*H/box.height());
        return Math.max(0,Math.min(W-1,px))+" "+Math.max(0,Math.min(H-1,py));
    }

    @Override public boolean onGenericMotionEvent(MotionEvent e) {
        if(e.getActionMasked()==MotionEvent.ACTION_SCROLL) {
            input.accept("move "+point(e.getX(),e.getY()));
            input.accept(e.getAxisValue(MotionEvent.AXIS_VSCROLL)>0?"wheel 4":"wheel 5");
            return true;
        }
        return super.onGenericMotionEvent(e);
    }

    @Override public boolean onHoverEvent(MotionEvent e) {
        if(e.getActionMasked()==MotionEvent.ACTION_HOVER_MOVE)
            input.accept("move "+point(e.getX(),e.getY()));
        return true;
    }

    @Override public boolean onTouchEvent(MotionEvent e) {
        float x=e.getX(),y=e.getY();
        switch(e.getActionMasked()) {
        case MotionEvent.ACTION_DOWN:
            if(!box.contains(x,y)) return false;
            requestFocus();
            wake();
            secondary=e.isButtonPressed(MotionEvent.BUTTON_SECONDARY) ||
                e.isButtonPressed(MotionEvent.BUTTON_STYLUS_PRIMARY);
            startX=x;startY=y;dragging=false;scrolling=false;
            break;
        case MotionEvent.ACTION_POINTER_DOWN:
            if(dragging) input.accept("up "+point(x,y));
            dragging=false;scrolling=true;lastScroll=y;
            input.accept("move "+point(x,y));
            break;
        case MotionEvent.ACTION_MOVE:
            if(scrolling) {
                if(e.getPointerCount()>1 && Math.abs(y-lastScroll)>getHeight()/35f) {
                    input.accept(y>lastScroll?"wheel 4":"wheel 5");
                    lastScroll=y;
                }
                break;
            }
            if(!dragging && !secondary && Math.hypot(x-startX,y-startY)>18) {
                dragging=true;
                input.accept("down "+point(startX,startY));
            }
            if(dragging) input.accept("move "+point(x,y));
            break;
        case MotionEvent.ACTION_CANCEL:
        case MotionEvent.ACTION_UP:
            if(dragging) input.accept("up "+point(x,y));
            else if(!scrolling && e.getActionMasked()==MotionEvent.ACTION_UP)
                input.accept((secondary || e.getEventTime()-e.getDownTime()>550?"menu ":"tap ")+point(x,y));
            dragging=false;
            break;
        }
        return true;
    }
}
