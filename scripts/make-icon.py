# A hub with five spokes: one dot per app of the first suite, in the middle the launcher.
from PIL import Image, ImageDraw
import math
N=1024
im=Image.new('RGBA',(N,N),(0,0,0,0)); d=ImageDraw.Draw(im)
d.rounded_rectangle((40,40,N-40,N-40),radius=210,fill=(30,33,44,255))
c=N/2; cols=[(255,107,107),(255,190,85),(98,214,140),(86,180,255),(178,132,255)]
pts=[(c+300*math.cos(math.radians(-90+72*i)),c+20+300*math.sin(math.radians(-90+72*i))) for i in range(5)]
for p in pts: d.line((c,c+20,*p),fill=(120,128,150,255),width=34)
for p,col in zip(pts,cols): d.ellipse((p[0]-88,p[1]-88,p[0]+88,p[1]+88),fill=col+(255,))
d.ellipse((c-125,c+20-125,c+125,c+20+125),fill=(240,243,250,255))
b='crates/hub-app/assets/'
im.resize((256,256),Image.LANCZOS).save(b+'icon-256.png',optimize=True)
im.save(b+'icon.ico',sizes=[(s,s) for s in (16,24,32,48,64,128,256)])
