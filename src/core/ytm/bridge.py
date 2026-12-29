"""One private JSON request per process. Secrets travel over anonymous pipes."""
import json
import logging
import sys
from urllib.parse import urlsplit

class Problem(Exception):
    pass

def clean(s):
    return "".join(ch for ch in str(s or "") if ch.isprintable())[:500]

def cover(uri):
    if not uri:
        return None
    raw = uri.strip().removeprefix("https://").removeprefix("http://").lstrip("/")
    url = "https://" + raw.replace("%%","200x200")
    u = urlsplit(url)
    host = u.hostname or ""
    if u.username or u.password or ":" in u.netloc:
        return None
    if host.endswith((".yandex.net",".yandex.ru",".yandex.com",".yandex.kz",".yandex.by",".yastatic.net")):
        return url
    return None

def track_cover(t):
    sources = [t.cover_uri] + [a.cover_uri for a in t.albums or []] + [t.og_image]
    return next((url for uri in sources if (url := cover(uri))), None)

def artists(obj):
    return ", ".join(clean(a.name) for a in obj.artists or [])

def track(t, occurrence=None):
    key = str(t.id)
    item = dict(id=key, title=clean(t.title) + (" (" + clean(t.version) + ")" if t.version else ""),
                artist=artists(t), webpage_url="https://music.yandex.ru/track/" + key,
                duration_ms=t.duration_ms, thumbnail=track_cover(t))
    return {"Track": dict(video_id=key, item=item, radio=None, occurrence=occurrence)}

def playable(t):
    return t and str(t.id).isdigit() and t.title and t.available is not False

def cards(tracks):
    return [track(t) for t in tracks if playable(t)]

def collection(title, subtitle, image, target, editable=False):
    return {"Collection":dict(title=clean(title),subtitle=clean(subtitle),
                              thumbnail=cover(image),target=target,editable=editable)}

def shelf(title, items, token=None):
    return dict(title=clean(title), items=items, continuation=token)

def page(title, *shelves):
    return dict(title=clean(title),shelves=[s for s in shelves if s["items"]],moods=[],skipped_cards=0)

def one(title, items, token=None):
    return page(title,shelf(title,items,token))

def playlist_card(p, own=False):
    target = {"DataPlaylist":str(p.kind)} if own else {"Playlist":f"{p.owner.uid}:{p.kind}"}
    image = getattr(p.cover, "uri", None) or next(iter(getattr(p.cover,"items_uri",None) or []),None)
    return collection(p.title, f"Плейлист · {p.track_count or 0}",image,target,own)

def likes(c, offset):
    ids = liked_ids(c)
    first = offset == 0
    while offset < len(ids):
        batch = ids[offset:offset+100]
        offset += len(batch)
        tracks = c.tracks(batch)
        if tracks is None:
            raise Problem("Яндекс не прислал данные треков. Нажми F4 для повтора")
        found = {str(t.id): t for t in tracks if playable(t)}
        items = [track(found[k]) for k in batch if k in found]
        if items:
            return one("Мне нравится",items,str(offset) if offset<len(ids) else None)
    if first and ids:
        raise Problem("Лайки есть, но треки недоступны. Нажми F4 для повтора")
    return page("Мне нравится")

def wave(c, seed, token):
    state = json.loads(token) if token else {}
    sid, recent = state.get("sid"), state.get("recent",[])
    source = seed[6:] if isinstance(seed,str) and seed.startswith("track:") and not token else None
    for _ in range(3):
        if sid:
            res = c.rotor_session_tracks(sid,queue=recent)
            if not res or res.unknown_session or res.terminated:
                sid = None
                continue
        else:
            res = c.rotor_session_new(seed,queue=recent,track_to_start_from=source,
                                      include_tracks_in_response=True)
            if not res or not res.radio_session_id:
                raise Problem("Не удалось открыть сессию волны")
            sid = res.radio_session_id
        items = []
        for entry in res.sequence or []:
            t = entry.track
            if playable(t) and str(t.id) not in recent:
                items.append(track(t))
                recent.append(str(t.id))
        if items:
            return one("Моя волна",items,json.dumps(dict(sid=sid,recent=recent[-80:],batch=res.batch_id)))
    raise Problem("Волна не вернула новых треков. Запусти её ещё раз")

def profile(uid, filename):
    import os
    from pathlib import Path
    if not str(uid).isdigit():
        raise Problem("Неизвестный аккаунт")
    root = Path(os.environ.get("LOCALAPPDATA") or Path(os.environ.get("XDG_CONFIG_HOME") or Path.home()/".config"))
    return root / "music-yandex" / (filename+"-"+str(uid)+".json")

def read_data(path, default):
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        if isinstance(data, type(default)):
            return data
    except (OSError,ValueError):
        pass
    return default

def write_data(path, data):
    import os
    tmp = path.with_suffix("."+str(os.getpid())+".tmp")
    try:
        path.parent.mkdir(parents=True,exist_ok=True)
        tmp.write_text(json.dumps(data,ensure_ascii=False),encoding="utf-8")
        tmp.replace(path)
    except OSError:
        tmp.unlink(missing_ok=True)
        return False
    return True

def heard(c):
    ids = read_data(profile(c.me.account.uid, "wave"), [])
    try:
        history = c.music_history(full_models_count=0,timeout=8)
        for tab in history.history_tabs or []:
            for group in tab.items or []:
                data = getattr(group.context,"data",None)
                ctx = getattr(data,"item_id",None)
                seeds = getattr(ctx,"seeds",None) or []
                if "user:onyourwave" not in seeds and getattr(ctx,"id",None)!="user:onyourwave":
                    continue
                for item in group.tracks or []:
                    ref = getattr(item.data, "item_id", None)
                    if ref and ref.track_id:
                        ids.append(str(ref.track_id).split(":")[0])
    except Exception:
        if not ids:
            raise Problem("История Яндекса недоступна, локальная история волны пока пуста") from None
    return list(dict.fromkeys(ids))

def liked_ids(c):
    data = c.users_likes_tracks()
    if data is None or data.tracks is None:
        raise Problem("Яндекс не прислал список лайков. Нажми F4 для повтора")
    return [str(t.id).split(":")[0] for t in data.tracks]

def personal(c, ids, artist=None, query=None):
    # The likes API supplies IDs only. Resolve missing cards once per account.
    path = profile(c.me.account.uid, "tracks")
    cache = read_data(path, {})
    missing = [key for key in ids if key not in cache]
    for start in range(0,len(missing),200):
        try:
            batch = c.tracks(missing[start:start+200]) or []
        except Exception:
            if start:
                write_data(path,cache)
            raise
        for t in batch:
            if playable(t):
                cache[str(t.id)] = [[str(a.id) for a in t.artists or []],track(t)]
        if (start+200)%1000==0:
            write_data(path,cache)
    if missing:
        write_data(path,cache)
    words = (query or "").casefold().replace("ё","е").split()
    output = []
    for key in ids:
        if key not in cache:
            continue
        people, card = cache[key]
        if artist and str(artist) not in people:
            continue
        meta = card["Track"]["item"]
        text = (meta["title"]+" "+meta["artist"]).casefold().replace("ё","е")
        if all(word in text for word in words):
            output.append(card)
    return output

def library_search(c, query, token):
    if query.startswith("@"):
        return browse(c,{"Search":query},token)
    ids = liked_ids(c)
    matched = personal(c,ids,query=query) if not token else []
    # Keep liked results even if the global search times out.
    state = json.loads(token) if token else {}
    n = state.get("page",0)
    try:
        result = search_catalog(c,query,"track",n)
    except Exception:
        if matched:
            return one("Только из любимых · глобальный поиск недоступен",matched)
        raise
    tracks = result.tracks if result else None
    seen = set(state.get("exclude",[])) | {card["Track"]["video_id"] for card in matched}
    preferred = set(ids)
    rest = []
    if tracks:
        for card in cards(tracks.results or []):
            key = card["Track"]["video_id"]
            if key not in seen:
                (matched if key in preferred else rest).append(card)
                seen.add(key)
    more = tracks and (n+1)*(tracks.per_page or 20)<(tracks.total or 0)
    next_page = json.dumps({"page":n+1,"exclude":sorted(seen)})
    return one("Сначала любимые · "+query,matched+rest,next_page if more else None)

def artist_target(a):
    return {"Browse":{"id":str(a.id),"params":"artist:"+clean(a.name)}}

def artist_page(c, arg, token):
    key = arg["id"]
    kind, name = arg["params"].split(":",1)
    if kind in ("liked","heard"):
        ids = liked_ids(c) if kind=="liked" else heard(c)
        title = "Мне нравится" if kind=="liked" else "Из моей волны"
        return one(name+" · "+title,personal(c,ids,artist=key))
    top,excluded = [],set()
    if kind=="popular":
        state = json.loads(token) if token else {}
        n = state.get("page",0)
        if not n:
            top = cards(c.artists_brief_info(key).popular_tracks or [])
            excluded = {item["Track"]["video_id"] for item in top}
        else:
            excluded = set(state["exclude"])
        name += " · По популярности"
    else:
        n = int(token or 0)
    result = c.artists_tracks(key,page=n,page_size=50)
    pager = result.pager
    more = (n+1)*(pager.per_page or 50)<pager.total if pager and pager.total is not None else len(result.tracks)==50
    shortcuts = []
    if not n and kind=="artist":
        for label,mode in [("По популярности","popular"),("Мне нравится","liked"),("Из моей волны","heard")]:
            shortcuts.append(collection(label,("S · "+name) if mode=="popular" else name,None,{"Browse":{"id":key,"params":mode+":"+name}}))
    rest = [t for t in cards(result.tracks) if t["Track"]["video_id"] not in excluded]
    next_page = json.dumps({"page":n+1,"exclude":sorted(excluded)}) if kind=="popular" else str(n+1)
    return one(name,shortcuts+top+rest,next_page if more else None)

def wave_settings(c):
    options = c.rotor_wave_settings(seeds="user:onyourwave")
    items = [collection("Запустить","F7 · Моя волна",None,"Wave"),
             collection("Сбросить","Все настройки",None,"WaveReset")]
    def add(group,name,seed):
        if name and seed and seed!="user:onyourwave":
            items.append(collection(name,group,None,{"WaveOption":{"group":group,"seed":seed}}))
    for prop,label in [("mood_energy","Настроение"),("diversity","Характер"),("language","Язык")]:
        restriction = getattr(options.setting_restrictions,prop,None)
        for val in getattr(restriction,"possible_values",None) or []:
            if not val.unspecified:
                add(label,val.name,val.serialized_seed)
    for block in options.blocks or []:
        for station in block.items or []:
            if station.id and station.id.type and station.id.tag:
                add("Занятие",station.name,station.id.type+":"+station.id.tag)
    if len(items)==2:
        raise Problem("Яндекс не вернул настройки волны. Повтори запрос через W")
    return one("Моя волна · Enter выбрать или снять · F7 слушать",items)


def browse(c, target, token):
    mode, arg = next(iter(target.items())) if isinstance(target,dict) else (target,None)
    if mode == "Home":
        shortcuts = [collection("Чарт России","Топ треков",None,"Explore"),
                     collection("Мировой чарт","Топ треков",None,"World"),
                     collection("Настроить волну","W · Параметры",None,"WaveSettings")]
        try:
            chart = cards(x.track for x in c.chart("russia",timeout=6).chart.tracks) if c.token else []
        except Exception:
            chart = []
        return one("Главная",shortcuts+chart)
    if mode in ("Explore","World"):
        region = "world" if mode=="World" else "russia"
        return one("Мировой чарт" if mode=="World" else "Чарт России",cards(x.track for x in c.chart(region).chart.tracks))
    if mode=="WaveSettings":
        return wave_settings(c)
    if mode=="CustomWave":
        if arg and all(x.startswith("track:") for x in arg):
            try:
                return wave(c,arg,token)
            except Exception:
                return wave(c,arg[0],None)
        return wave(c,["user:onyourwave"]+arg,token)
    if mode=="LibrarySearch":
        return library_search(c,arg,token)
    if mode=="ArtistForTrack":
        people = [a for a in c.tracks([arg])[0].artists or [] if a.id]
        if not people:
            raise Problem("У трека нет страницы исполнителя")
        if len(people)==1:
            return artist_page(c,artist_target(people[0])["Browse"],token)
        return one("Исполнители", [collection(a.name,"Исполнитель",getattr(getattr(a,"cover",None),"uri",None),artist_target(a)) for a in people])
    if mode == "Likes":
        return likes(c,int(token or 0))
    if mode == "Library":
        own = [playlist_card(p,True) for p in c.users_playlists_list()]
        saved = [playlist_card(like.playlist) for like in c.users_likes_playlists()
                 if like.playlist and like.playlist.owner and like.playlist.owner.uid != c.me.account.uid]
        return one("Моя музыка · плейлисты и сохранённые треки",
                   [collection("Мне нравится","F4 · Все песни",None,"Likes")]+own+saved)
    if mode in ("Playlist","DataPlaylist"):
        owner,kind = arg.split(":") if mode=="Playlist" else (None,arg)
        p = c.users_playlists(kind,user_id=owner)
        items = []
        for index,entry in enumerate(p.tracks or []):
            if playable(entry.track):
                occ = {"Data":f"{p.revision}:{index}"} if owner is None else None
                items.append(track(entry.track,occ))
        return one(p.title,items)
    if mode == "Browse":
        if (arg.get("params") or "").startswith(("artist:","liked:","heard:","popular:")):
            return artist_page(c,arg,token)
        a = c.albums_with_tracks(arg["id"])
        return one(a.title,cards(t for vol in a.volumes for t in vol))
    if mode == "Video":
        return one("Трек",cards(c.tracks([arg])))
    if mode in ("Wave","Watch"):
        if not c.token:
            raise Problem("Для волны войди в аккаунт через O")
        return wave(c,"user:onyourwave" if mode=="Wave" else "track:"+arg["video_id"],token)
    if mode == "Search":
        n = int(token or 0)
        artist_only = arg.startswith("@")
        query = arg[1:].strip() if artist_only else arg
        res = search_catalog(c, query, "artist" if artist_only else ("track" if n else "all"), n)
        if not res:
            return page(arg)
        tracks = res.tracks
        items = cards(tracks.results or []) if tracks else []
        more = tracks and (n+1)*(tracks.per_page or 20)<(tracks.total or 0)
        rows = [shelf("Треки",items,str(n+1) if more else None)]
        if (not n or artist_only) and res.artists:
            people = [collection(a.name,"Исполнитель",getattr(a.cover,"uri",None),
                       {"Browse":{"id":str(a.id),"params":"artist:"+clean(a.name)}})
                      for a in res.artists.results or [] if a.id]
            if artist_only:
                more = (n+1)*(res.artists.per_page or 20)<(res.artists.total or 0)
                return one("Исполнители",people,str(n+1) if more else None)
            if people:
                rows.insert(0,shelf("Исполнители",people[:3]))
                if len(people)>3:
                    rows.append(shelf("Ещё исполнители",people[3:]))
        if not n and res.albums:
            rows.append(shelf("Альбомы",[collection(a.title,artists(a),a.cover_uri,
                {"Browse":{"id":str(a.id),"params":None}}) for a in res.albums.results or []]))
        if not n and res.playlists:
            rows.append(shelf("Плейлисты",[playlist_card(p) for p in res.playlists.results or [] if p.owner]))
        return page(arg,*rows)
    raise Problem("Неизвестный раздел")

def search_catalog(client, query, kind, page_number):
    from yandex_music.exceptions import TimedOutError
    try:
        return client.search(query, type_=kind, page=page_number, timeout=9)
    except TimedOutError:
        try:
            return client.search(query, type_=kind, page=page_number, timeout=16)
        except TimedOutError:
            raise Problem("Яндекс долго отвечает. Повтори поиск через /") from None


def account_ratings(client):
    def ids(result):
        if result is None:
            raise Problem("Яндекс не прислал список оценок")
        return [str(track.id) for track in result.tracks or []]
    return {"likes":ids(client.users_likes_tracks()), "dislikes":ids(client.users_dislikes_tracks())}


def edit(c, mutation):
    mode, arg = next(iter(mutation.items()))
    if mode=="Create":
        return bool(c.users_playlists_create(arg,visibility="private"))
    if mode == "PlaylistLike":
        playlist = arg["playlist"]
        if "DataPlaylist" in playlist:
            owner, kind = c.me.account.uid, playlist["DataPlaylist"]
        else:
            owner, kind = playlist["Playlist"].split(":")
        # A link can contain an owner's login; the API expects the numeric UID.
        if not str(owner).isdigit():
            owner = c.users_playlists(kind,user_id=owner).owner.uid
        operation = c.users_likes_playlists_add if arg["liked"] else c.users_likes_playlists_remove
        return bool(operation([f"{owner}:{kind}"]))
    key = arg["video_id"]
    if mode == "PlayingRating":
        if arg["positive"]:
            apply = c.users_likes_tracks_add if arg["add"] else c.users_likes_tracks_remove
            clear_previous = c.users_dislikes_tracks_remove
        else:
            apply = c.users_dislikes_tracks_add if arg["add"] else c.users_dislikes_tracks_remove
            clear_previous = c.users_likes_tracks_remove
        if not apply([key]):
            return False
        return not arg["remove_opposite"] or bool(clear_previous([key]))
    if mode == "Dislike":
        operation = c.users_dislikes_tracks_add if arg["disliked"] else c.users_dislikes_tracks_remove
        return bool(operation([key]))
    if mode=="Rate":
        fn = c.users_likes_tracks_add if arg["liked"] else c.users_likes_tracks_remove
        return bool(fn([key]))
    kind = arg["playlist"]["DataPlaylist"]
    p = c.users_playlists(kind)
    if mode=="Add":
        t = c.tracks([key])[0]
        return bool(c.users_playlists_insert_track(kind,key,t.albums[0].id,revision=p.revision))
    if mode=="Remove":
        revision,index = map(int,arg["occurrence"]["Data"].split(":"))
        if p.revision!=revision or index<0 or index>=len(p.tracks) or str(p.tracks[index].id)!=key:
            raise Problem("Плейлист изменился. Открой его заново")
        return bool(c.users_playlists_delete_track(kind,index,index+1,revision=revision))
    return False

def raw_stream(c, key, quality, codec, timeout):
    info = c.tracks_file_info(key, quality=quality, codecs=[codec],
                              transport="raw", timeout=timeout).download_info
    if (info.codec != codec or info.transport != "raw" or info.key or
        str(info.track_id).split(":")[0] != str(key) or getattr(info, "preview", False) or
        info.quality not in (("lossless",) if codec == "flac" else ("hq","nq"))):
        return None
    # Only use alternative links supplied for this exact file by the service.
    links = {}
    for link in [info.url, *(getattr(info, "urls", None) or [])]:
        if not isinstance(link, str):
            continue
        parsed = urlsplit(link)
        if parsed.scheme == "https" and parsed.hostname and not parsed.username and not parsed.password:
            links.setdefault(parsed.hostname, link)
    if not links:
        return None
    urls = list(links.values())
    stream = dict(url=urls[0], ext=codec, kbps=0 if codec=="flac" else int(info.bitrate or 0))
    if len(urls)>1:
        stream["backup"] = urls[1]
    return stream

def audio(c,key,quality="high",detail=False,retry=False):
    from yandex_music.exceptions import TimedOutError
    if not c.token:
        raise Problem("Войди в Яндекс Музыку через O → Войти по коду")
    if retry or quality in ("lossless","auto"):
        try:
            if retry:
                stream = raw_stream(c,key,"nq" if quality=="low" else "hq","mp3",6)
            else:
                stream = raw_stream(c,key,"lossless","flac",4 if quality=="auto" else 9)
            if stream:
                return stream if detail else stream["url"]
        except Exception:
            pass
    try:
        available = c.tracks_download_info(key,timeout=8)
    except (TimeoutError, TimedOutError):
        try:
            available = c.tracks_download_info(key,timeout=12)
        except (TimeoutError, TimedOutError):
            raise Problem("Таймаут Яндекса при получении ссылки на трек. Проверь сеть или VPN") from None
    variants = [v for v in available or [] if v.codec=="mp3" and not v.preview]
    if not variants:
        raise Problem("Нет полного MP3. Проверь подписку и доступность трека")
    for v in sorted(variants,key=lambda v:v.bitrate_in_kbps or 0,reverse=quality!="low"):
        try:
            link = v.get_direct_link(timeout=8)
            if urlsplit(link).scheme=="https":
                return {"url":link,"ext":"mp3","kbps":int(v.bitrate_in_kbps or 0)} if detail else link
        except Exception:
            continue
    raise Problem("Не удалось получить аудио. Попробуй ещё раз")

def emit(**reply):
    print(json.dumps(reply,ensure_ascii=False),flush=True)

def run(req):
    from yandex_music import Client
    op = req["op"]
    c = Client(req.get("token"))
    if op=="login":
        def show(d):
            emit(code=dict(verification_url=d.verification_url,user_code=d.user_code,expires=min(300,d.expires_in or 300)))
        return {"token":c.device_auth(show,device_name="ECHO",timeout=300).access_token}
    if op=="audio":
        return audio(c,req["id"],req.get("quality","high"),True,req.get("retry",False))
    target = req.get("target")
    public_search = isinstance(target,dict) and ("Search" in target or "Browse" in target)
    if isinstance(target,dict) and (target.get("Browse",{}).get("params") or "").startswith(("liked:","heard:")):
        public_search = False
        if not c.token:
            raise Problem("Войди через F6, чтобы увидеть свои треки")
    if req.get("token") and not public_search:
        c.init()
        if not c.me or not c.me.account or not c.me.account.uid:
            raise Problem("Сессия истекла. Войди заново через O")
    if op=="me":
        a = c.me.account
        return [clean(a.display_name or a.login or a.uid),str(a.uid)]
    if op=="ratings" and c.token:
        return account_ratings(c)
    if op=="editable" and c.token:
        return [(clean(p.title), {"DataPlaylist":str(p.kind)}) for p in c.users_playlists_list()]
    if op=="edit" and c.token:
        return edit(c,req["mutation"])
    return browse(c,req["target"],req.get("next"))

if __name__=="__main__":
    logging.disable(logging.CRITICAL)
    try:
        emit(result=run(json.load(sys.stdin)))
    except Problem as e:
        emit(error=str(e))
    except Exception as e:
        # API exceptions may contain private URLs. Only show the class.
        emit(error="Ошибка Яндекс Музыки ("+type(e).__name__+"). Проверь сеть и вход через O")
