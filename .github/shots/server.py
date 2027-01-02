# A made-up Jellyfin server with invented titles, for screenshots only.
import json,re,os
from http.server import *
from urllib.parse import urlparse,parse_qs
D=os.path.dirname(os.path.abspath(__file__));MIN=600000000
T=[#id,name,type,year,rating,cert,genres,minutes,critic,overview
('saltglass','Saltglass','Movie',2026,8.2,'GB-12',['Drama','Mystery'],111,93,'When the tide uncovers a long-lost research station, two sisters return to the island where they grew up. Inside, they find a logbook that could explain why their father disappeared twenty years ago.'),
('meridian','Meridian Signal','Series',2024,8.6,'GB-15',['Science Fiction','Thriller'],48,91,'A night-shift engineer at a desert observatory hears a broadcast that will not be sent for another six days.'),
('juniper','The Juniper Letters','Series',2022,8.0,'GB-PG',['Drama','Romance'],52,88,'Every autumn a letter arrives at Juniper House, addressed to whoever lives there next.'),
('sleeper','The Last Sleeper','Movie',2025,7.8,'GB-12',['Mystery','Crime'],104,86,'The final overnight train across the mountains leaves with forty passengers. It arrives with forty-one.'),
('copper','Copper Summer','Movie',2023,7.5,'GB-PG',['Drama','Family'],98,84,'Three cousins spend one long, hot summer trying to save a farm that nobody else believes in.'),
('lanterns','Nine Lanterns','Movie',2026,8.4,'GB-12',['Adventure','Fantasy'],126,95,'A ferryman must light nine lanterns along a river that is slowly forgetting its own name.'),
('orchard','The Glass Orchard','Series',2025,8.1,'GB-12',['Fantasy','Drama'],45,90,'In a greenhouse at the edge of town, each tree grows fruit from a different possible year.'),
('lowtide','Low Tide Radio','Series',2026,7.9,'GB-12',['Comedy','Drama'],31,89,'Two rival presenters are forced to share one small radio station inside a working lighthouse.'),
('tin','Tin Constellations','Movie',2024,7.6,'GB-U',['Animation','Family'],87,92,'A toymaker builds a new night sky for a city that has not seen the stars in a generation.'),
('vega','Halfway to Vega','Movie',2025,7.9,'GB-12',['Science Fiction','Adventure'],132,87,'Twelve years into a one-way mission, the crew receive a message asking them to turn around.'),
('mile','Every Quiet Mile','Movie',2022,7.4,'GB-12',['Drama','Road'],109,83,'A retired postal driver sets out to deliver the last undelivered letter of a forty-year career.'),
('ferry','Winter Ferry','Movie',2021,7.7,'GB-PG',['Comedy','Romance'],96,85,'Snowed in aboard an ageing ferry, the crew and passengers decide to hold New Year early.'),
('balloon','Above Marrow Hill','Movie',2025,7.8,'GB-U',['Family','Adventure'],94,88,'A grounded balloonist and her grandson set out to win back the sky.'),
('skyline','Ten to Midnight','Movie',2024,8.0,'GB-15',['Thriller'],101,90,'The city clock stops at 11.50, and nobody in the building can agree when.'),
('whale','The Slow Whale','Movie',2023,8.3,'GB-PG',['Documentary'],92,96,'A year beside the oldest whale in the northern sea.'),
('tent','Camp Nowhere Else','Movie',2026,7.6,'GB-12',['Comedy'],99,85,'Six strangers book the same remote pitch for the same quiet weekend.'),
('motel','Vacancy on Route Nine','Movie',2022,7.5,'GB-15',['Mystery'],106,84,'The sign says there is a room. The register says there has never been one.'),
('bridge','A Bridge in Fog','Movie',2021,7.9,'GB-12',['Drama'],118,89,'The engineer who closed the bridge is asked to walk across it once more.')]
EP=['The Quiet Band','Six Days Early','Static Bloom','Dead Air','Long Count','Two Receivers','The Keeper of Hours','An Echo in the Static']
def item(t,**x):
    i,n,ty,y,r,c,g,m,cr,o=t
    v={"Id":i,"Name":n,"Type":ty,"ProductionYear":y,"CommunityRating":r,"CriticRating":cr,"OfficialRating":c,"Genres":g,"RunTimeTicks":m*MIN,"Overview":o,"ImageTags":{"Primary":"t"},"BackdropImageTags":["b"],"LocalTrailerCount":1,"Studios":[{"Name":"Harbour Lane Pictures"}],"UserData":{"PlaybackPositionTicks":0,"Played":False,"IsFavorite":i in('lanterns','orchard','saltglass')},"PremiereDate":f"{y}-10-02T00:00:00Z",
    "MediaStreams":[{"Type":"Video","Width":3840,"Height":2160,"VideoRange":"HDR","VideoRangeType":"HDR10","Codec":"hevc"},{"Type":"Audio","Codec":"eac3","Channels":6,"Language":"eng","DisplayTitle":"English 5.1"}],
    "People":[{"Id":f"p{k}","Name":a,"Role":b,"Type":"Actor"} for k,(a,b) in enumerate([("Mara Ellwood","Isla"),("Tobias Renn","Callum"),("Priya Castellan","Dr Voss"),("Oren Whitlock","The Keeper")])]}
    if ty=='Series': v.update(ChildCount=2,RecursiveItemCount=16); v['UserData']['UnplayedItemCount']={'meridian':3,'juniper':5}.get(i,8)
    v.update(x); return v
L=[item(t) for t in T]; BY={v['Id']:v for v in L}
BY['saltglass']['UserData']['PlaybackPositionTicks']=38*MIN
OV={'orchard':['Wren inherits a greenhouse, a ring of keys and one firm instruction.','The pear tree offers a year in which the flood never came.','A visitor asks for a fruit that has not ripened yet.','Two versions of the same afternoon refuse to agree.','The gardeners vote on which future to prune.','Something is growing outside the glass.','Wren tastes the one fruit everyone has avoided.','The harvest, and everything it costs.']}
ON=['Root and Key','The Flood Year','Unripe','Twice on Tuesday','Pruning Season','Outside the Glass','Bitter Fruit','Harvest']
def eps(sid):
    s=BY[sid]; out=[]
    for se in (1,2):
        for e in range(1,9):
            n=EP[e-1] if se==2 or sid!='meridian' else EP[8-e]
            if sid=='orchard': n=ON[e-1]
            out.append({"Id":f"{sid}-{se}-{e}","Name":n,"SeriesId":sid,"SeriesName":s['Name'],"Type":"Episode","ParentIndexNumber":se,"IndexNumber":e,"SeasonName":f"Season {se}","RunTimeTicks":s['RunTimeTicks'],"Overview":OV.get(sid,[s["Overview"]]*8)[e-1],"CommunityRating":round(7.8+(e*7%9)/10,1),"ProductionYear":s['ProductionYear'],"OfficialRating":s['OfficialRating'],"Genres":s['Genres'],"MediaStreams":s['MediaStreams'],"ImageTags":{"Primary":"t"},"ParentBackdropImageTags":["b"],"UserData":{"Played":se==1 and(sid!="orchard" or e<3),"PlaybackPositionTicks":int(s["RunTimeTicks"]*.55) if (sid,se,e)==("orchard",1,3) else 0}})
    return out
def ep(i,pct):
    v=next(e for e in eps(i.split('-')[0]) if e['Id']==i); v['UserData']['PlaybackPositionTicks']=int(v['RunTimeTicks']*pct); return v
def resume():
    m=item(T[3]); m['UserData']['PlaybackPositionTicks']=int(m['RunTimeTicks']*.34)
    return [ep('meridian-2-5',.78),ep('juniper-2-2',.42),m]
def find(i):
    if i in BY: return BY[i]
    for v in resume():
        if v['Id']==i: return v
    if '-' in i: return ep(i,0)
    return {"Id":i,"Name":"Mara Ellwood","Type":"Person"}
ORDER=['lanterns','saltglass','lowtide','vega','sleeper','orchard','meridian','tin','copper','juniper','mile','ferry','whale','skyline','tent','balloon','bridge','motel']
SESS=[{"Id":"s1","UserId":"usr","UserName":"Alex","Client":"Fynvi","DeviceName":"Living room PC","NowPlayingItem":None,"PlayState":{"PositionTicks":41*MIN,"IsPaused":False,"PlayMethod":"DirectPlay"}},{"Id":"s2","UserId":"u2","UserName":"Sam","Client":"Jellyfin Web","DeviceName":"Laptop","NowPlayingItem":None,"PlayState":{"PositionTicks":20*MIN,"IsPaused":False,"PlayMethod":"Transcode"}}]
class H(BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(s,*a): pass
    def go(s):
        s.rfile.read(int(s.headers.get('content-length') or 0))
        u=urlparse(s.path);p=u.path;q={k:v[0] for k,v in parse_qs(u.query).items()};print(s.command,s.path[:150],flush=True)
        mime='application/json';code=200;ex={}
        seg=p.split('/')
        if p=='/Users/AuthenticateByName': d={"User":{"Id":"usr","Name":"Alex"},"AccessToken":"dummy"}
        elif p in('/Users/Me','/Users/usr'): d={"Id":"usr","Name":"Alex","Policy":{"IsAdministrator":True}}
        elif p=='/System/Info/Public': d={"Version":"10.11.0","ServerName":"Home"}
        elif p=='/Sessions':
            a=json.loads(json.dumps(SESS));a[0]['NowPlayingItem']=BY['saltglass'];a[1]['NowPlayingItem']=find('meridian-2-5');d=a
        elif p=='/UserItems/Resume': d={"Items":resume()}
        elif p=='/Shows/NextUp': d={"Items":[ep('orchard-2-3',0),ep('lowtide-2-1',0)]}
        elif re.match('/Shows/[^/]+/Episodes',p): d={"Items":eps(seg[2]) if seg[2] in BY else []}
        elif p.endswith('/Similar'): d={"Items":[BY[i] for i in ORDER if i!=seg[2]]}
        elif re.match('/Items/[^/]+/LocalTrailers',p): d=[{"Id":seg[2]+"~t","Type":"Trailer"}]
        elif p.endswith('/PlaybackInfo'): d={"PlaySessionId":"s","MediaSources":[{"Id":"file","SupportsDirectPlay":True}]}
        elif '/Images/' in p:
            i=seg[2].split('-')[0];k='poster' if 'Primary' in p and '-' not in seg[2] else 'backdrop'
            f=f'{D}/art/{i}-{k}.jpg'
            if '-' in seg[2] and os.path.exists(f"{D}/art/{i}-ep{seg[2][-1]}.jpg"): f=f"{D}/art/{i}-ep{seg[2][-1]}.jpg"
            if 'Logo' in p or not os.path.exists(f): code=404;d={}
            else: mime='image/jpeg';d=open(f,'rb').read()
        elif p.startswith('/Videos/') and seg[-1].startswith('stream'):
            f=f"{D}/vid/{'film' if seg[2]=='saltglass' else seg[2].split('~')[0].split('-')[0]}.mp4";n=os.path.getsize(f);a=0;r=s.headers.get('Range');e=n-1
            if r:
                m=re.match(r'bytes=(\d+)-(\d*)',r);a=int(m[1]);e=int(m[2]) if m[2] else e;code=206;ex['Content-Range']=f'bytes {a}-{e}/{n}'
            ex['Accept-Ranges']='bytes';mime='video/mp4'
            with open(f,'rb') as h: h.seek(a);d=h.read(e-a+1)
        elif re.match('/Users/usr/Items/[^/]+$',p): d=find(seg[-1])
        elif p=='/Items':
            ty=q.get('IncludeItemTypes','Movie,Series').split(',');v=[BY[i] for i in ORDER]
            if ty==['Episode']: v=[ep('lowtide-2-1',0),ep('orchard-2-3',0),ep('meridian-2-6',0)]
            elif 'IsPlayed=true' in u.query: v=[BY['saltglass']]
            else:
                v=[x for x in v if x['Type'] in ty]
                if 'IsFavorite' in u.query: v=[x for x in v if x['UserData']['IsFavorite']]
                if q.get('SortBy')=='Random': v=[BY['saltglass']]+[x for x in v if x['Id']!='saltglass']
                if 'searchTerm' in q: v=[x for x in v if q['searchTerm'].lower() in x['Name'].lower()]
            st=int(q.get('StartIndex',0));d={"Items":v[st:st+int(q.get('Limit',60))],"TotalRecordCount":len(v)}
        else: d={"Items":[],"TotalRecordCount":0}
        if not isinstance(d,bytes): d=json.dumps(d).encode()
        try:
            s.send_response(code);s.send_header('Content-Type',mime);s.send_header('Content-Length',str(len(d)))
            for k,v in ex.items(): s.send_header(k,v)
            s.end_headers();s.wfile.write(d)
        except OSError: s.close_connection=True
    do_GET=do_POST=do_DELETE=go
ThreadingHTTPServer(('127.0.0.1',8096),H).serve_forever()
