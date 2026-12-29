import importlib.util
import json
from pathlib import Path
from types import SimpleNamespace as N
import unittest
from unittest.mock import Mock, patch
from yandex_music import Client, Track

spec = importlib.util.spec_from_file_location("bridge", Path(__file__).resolve().parents[1]/"src/core/ytm/bridge.py")
b = importlib.util.module_from_spec(spec)
spec.loader.exec_module(b)

def song(i):
    return Track.de_json(dict(id=str(i),title="Песня",available=True,artists=[{"id":1,"name":"Автор"}],
                              coverUri="avatars.yandex.net/get-music-content/123/%%",durationMs=90000),None)

class Tests(unittest.TestCase):
    def test_audio_mirrors_are_for_one_authorized_format(self):
        c = Mock(token="dummy")
        info = N(codec="flac",quality="lossless",transport="raw",key=None,track_id="123",
                 url="https://first.invalid/one",urls=["https://first.invalid/other",
                 "http://insecure.invalid/path","https://user@unsafe.invalid/path","https://second.invalid/two"])
        c.tracks_file_info.return_value=N(download_info=info)
        stream=b.audio(c,"123","auto",True)
        self.assertEqual(stream["backup"],"https://second.invalid/two")
        self.assertEqual(stream["url"],info.url)
        info.codec,info.quality,info.bitrate="mp3","hq",320
        self.assertEqual(b.audio(c,"123","high",True,True)["ext"],"mp3")
        c.tracks_file_info.assert_called_with("123",quality="hq",codecs=["mp3"],transport="raw",timeout=6)
        c.tracks_download_info.assert_not_called()
        info.preview=True
        c.tracks_download_info.return_value=[]
        with self.assertRaises(b.Problem):
            b.audio(c,"123","high",True,True)

    def test_audio_metadata_timeout_retries_once(self):
        from yandex_music.exceptions import TimedOutError
        c=Mock(token="dummy")
        mp3=N(codec="mp3",preview=False,bitrate_in_kbps=192,get_direct_link=lambda timeout:"https://cdn.invalid/file")
        c.tracks_download_info.side_effect=[TimedOutError(),[mp3]]
        self.assertEqual(b.audio(c,"123"),"https://cdn.invalid/file")
        self.assertEqual(c.tracks_download_info.call_count,2)
        c.tracks_download_info.side_effect=TimedOutError()
        with self.assertRaisesRegex(b.Problem,"Таймаут"):
            b.audio(c,"123")
        self.assertEqual(c.tracks_download_info.call_count,4)

    def test_quality_raw_flac_and_fallback(self):
        client = Mock(token="dummy")
        flac = N(codec="flac", quality="lossless", transport="raw", key=None,
                 track_id="123:55", url="https://test.invalid/song.flac")
        client.tracks_file_info.return_value = N(download_info=flac)
        self.assertEqual(b.audio(client,"123","auto",True),dict(url=flac.url,ext="flac",kbps=0))
        client.tracks_download_info.assert_not_called()
        def variant(rate, preview=False):
            return N(codec="mp3", preview=preview, bitrate_in_kbps=rate,
                     get_direct_link=lambda timeout: f"https://test.invalid/{rate}")
        client.tracks_download_info.return_value=[variant(96),variant(320),variant(400,True)]
        for field, value in (("transport","encraw"),("key","present"),("codec","aac"),
                              ("track_id","124"),("url","http://test.invalid/bad")):
            with patch.object(flac,field,value):
                self.assertEqual(b.audio(client,"123","lossless",True)["kbps"],320)
        client.tracks_file_info.side_effect = TimeoutError()
        self.assertEqual(b.audio(client,"123","auto",True)["kbps"],320)
        self.assertEqual(b.audio(client,"123","low",True)["kbps"],96)
        client.tracks_download_info.return_value=[variant(320,True)]
        with self.assertRaises(b.Problem):
            b.audio(client,"123","auto")

    def test_account_ratings_and_switching_from_like_to_dislike(self):
        client = Mock()
        client.users_likes_tracks.return_value=N(tracks=[N(id=11)])
        client.users_dislikes_tracks.return_value=N(tracks=[])
        self.assertEqual(b.account_ratings(client),{"likes":["11"],"dislikes":[]})
        action=dict(video_id="11",positive=False,add=True,remove_opposite=True)
        self.assertTrue(b.edit(client,{"PlayingRating":action}))
        client.users_dislikes_tracks_add.assert_called_once_with(["11"])
        client.users_likes_tracks_remove.assert_called_once_with(["11"])
        self.assertTrue(b.edit(client,{"PlayingRating":dict(action,add=False,remove_opposite=False)}))
        client.users_dislikes_tracks_remove.assert_called_once_with(["11"])
        client.users_dislikes_tracks.return_value=None
        with self.assertRaises(b.Problem):
            b.account_ratings(client)
    def test_collection_writes(self):
        client = Mock()
        for action,field,method in [
            ("Rate","liked","users_likes_tracks"),
            ("Dislike","disliked","users_dislikes_tracks"),
        ]:
            for enabled,suffix in [(True,"add"),(False,"remove")]:
                b.edit(client,{action:{"video_id":"42",field:enabled}})
                getattr(client,method+"_"+suffix).assert_called_once_with(["42"])
        b.edit(client,{"PlaylistLike":{"playlist":{"Playlist":"10:7"},"liked":True}})
        client.users_likes_playlists_add.assert_called_once_with(["10:7"])
        client.users_playlists.return_value=N(revision=3)
        client.tracks.return_value=[N(albums=[N(id=8)])]
        b.edit(client,{"Add":{"video_id":"42","playlist":{"DataPlaylist":"7"}}})
        client.users_playlists_insert_track.assert_called_once_with("7","42",8,revision=3)

    def test_retry_after_search_timeout(self):
        from yandex_music.exceptions import TimedOutError
        client = Mock()
        client.search.side_effect = [TimedOutError(), "results"]
        self.assertEqual(b.search_catalog(client,"Кино","artist",0),"results")
        self.assertEqual(client.search.call_count,2)
    def test_artist_search_and_tracks(self):
        c = Mock()
        person = N(id=12,name="Кино",cover=None)
        c.search.return_value = N(tracks=None,artists=N(results=[person],per_page=20,total=1))
        row = b.browse(c,{"Search":"@Кино"},None)["shelves"][0]
        c.search.assert_called_once_with("Кино",type_="artist",page=0,timeout=9)
        target = row["items"][0]["Collection"]["target"]
        c.artists_tracks.return_value=N(tracks=[song(1)],pager=N(total=90,per_page=50))
        row = b.browse(c,target,None)["shelves"][0]
        self.assertEqual(row["continuation"],"1")
        self.assertEqual(row["title"],"Кино")

    def test_track_wave(self):
        c = Mock()
        c.rotor_session_new.return_value=N(sequence=[N(track=song(7))],batch_id="a",radio_session_id="song")
        result = b.browse(c,{"Watch":{"video_id":"7"}},None)
        self.assertEqual(c.rotor_session_new.call_args.args[0],"track:7")
        self.assertEqual(c.rotor_session_new.call_args.kwargs["track_to_start_from"],"7")
        self.assertTrue(result["shelves"][0]["continuation"])

    def test_album_cover_fallback(self):
        t=N(cover_uri=None,og_image=None,albums=[N(cover_uri="//avatars.yandex.ru/get-music-content/a/%%")])
        self.assertEqual(b.track_cover(t),"https://avatars.yandex.ru/get-music-content/a/200x200")
        self.assertIsNone(b.cover("https://notyandex.net/a"))

    def test_auth(self):
        with patch.object(Client,"device_auth",return_value=N(access_token="mock")) as auth:
            self.assertEqual(b.run({"op":"login"}),{"token":"mock"})
            auth.assert_called_once()
        self.assertIn("Authorization",Client("mock").request.headers)

    def test_search(self):
        c=Mock()
        c.search.return_value=N(tracks=N(per_page=1,total=2,results=[song(42)]),albums=None,playlists=None,artists=None)
        shelf=b.browse(c,{"Search":"Кино"},None)["shelves"][0]
        self.assertEqual(shelf["continuation"],"1")
        self.assertEqual(shelf["items"][0]["Track"]["item"]["artist"],"Автор")

    def test_likes_missing_reply_is_not_an_empty_profile(self):
        c=Mock()
        for reply in [None,N(tracks=None)]:
            c.users_likes_tracks.return_value=reply
            with self.assertRaises(b.Problem):
                b.likes(c,0)
        c.users_likes_tracks.return_value=N(tracks=[])
        self.assertEqual(b.likes(c,0)["shelves"],[])

    def test_likes_missing_metadata_and_compound_ids(self):
        c=Mock()
        c.users_likes_tracks.return_value=N(tracks=[N(id="42:7")])
        c.tracks.return_value=[]
        with self.assertRaises(b.Problem):
            b.likes(c,0)
        c.tracks.return_value=[song(42)]
        self.assertEqual(b.likes(c,0)["shelves"][0]["items"][0]["Track"]["video_id"],"42")

    def test_likes(self):
        c=Mock()
        c.users_likes_tracks.return_value=N(tracks=[N(id=i) for i in range(101)])
        c.tracks.side_effect=lambda ids:[song(i) for i in ids[::-1]]
        shelf=b.likes(c,0)["shelves"][0]
        self.assertEqual(shelf["items"][0]["Track"]["video_id"],"0")
        more=b.browse(c,"Likes",shelf["continuation"])["shelves"][0]
        self.assertEqual(more["items"][0]["Track"]["video_id"],"100")
        self.assertIsNone(more["continuation"])

    def test_wave(self):
        c=Mock()
        c.rotor_session_new.return_value=N(sequence=[N(track=song(1))],batch_id="a",radio_session_id="personal")
        c.rotor_session_tracks.return_value=N(sequence=[N(track=song(1)),N(track=song(2))],batch_id="b",terminated=False,unknown_session=False)
        token=b.browse(c,"Wave",None)["shelves"][0]["continuation"]
        self.assertEqual(c.rotor_session_new.call_args.args[0],"user:onyourwave")
        shelf=b.browse(c,"Wave",token)["shelves"][0]
        self.assertEqual([t["Track"]["video_id"] for t in shelf["items"]],["2"])
        self.assertEqual(json.loads(shelf["continuation"])["sid"],"personal")

    def test_no_preview(self):
        c=Mock()
        c.tracks_download_info.return_value=[N(codec="mp3",preview=True)]
        with self.assertRaises(b.Problem):
            b.audio(c,"1")
        c.tracks_download_info.return_value.append(N(codec="mp3",preview=False,bitrate_in_kbps=192,get_direct_link=lambda timeout:"https://test.example/a"))
        self.assertEqual(b.audio(c,"1"),"https://test.example/a")

    def test_stale_playlist(self):
        c=Mock()
        c.users_playlists.return_value=N(revision=9)
        with self.assertRaises(b.Problem):
            b.edit(c,{"Remove":dict(video_id="1",playlist={"DataPlaylist":"3"},occurrence={"Data":"8:0"})})
        c.users_playlists_delete_track.assert_not_called()

class NewFeatures(unittest.TestCase):
    def setUp(self):
        import tempfile
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        env = patch.dict("os.environ",{"LOCALAPPDATA":self.tmp.name})
        env.start()
        self.addCleanup(env.stop)
        self.c = Mock()
        self.c.me.account.uid = 12
        self.c.tracks.side_effect = lambda keys: [song(k) for k in keys]
        self.c.users_likes_tracks.return_value = N(tracks=[N(id=7),N(id=8)])
        self.c.artists_tracks.return_value = N(pager=N(total=3,per_page=50),tracks=[song(1),song(2),song(3)])

    def ids(self,row):
        return [t["Track"]["video_id"] for t in row["items"] if "Track" in t]

    def test_wave_restrictions_and_station(self):
        from yandex_music import WaveSettings
        def choice(name,seed):
            return dict(name=name,type="enum",possibleValues=[
                dict(value="any",name="Любое",unspecified=True,serializedSeed="setting:any"),
                dict(value="one",name=name,serializedSeed=seed)])
        data = dict(settingRestrictions=dict(language=choice("Русский","settingLanguage:ru"),
            diversity=choice("Открытия","settingDiversity:discover"),moodEnergy=choice("Бодро","settingMoodEnergy:fun")))
        options = WaveSettings.de_json(data,None)
        self.c.rotor_wave_settings.return_value=N(setting_restrictions=options.setting_restrictions,
            blocks=[N(items=[N(id=N(type="activity",tag="run"),name="Бег")])])
        row = b.browse(self.c,"WaveSettings",None)["shelves"][0]
        self.assertEqual([x["Collection"]["target"]["WaveOption"]["seed"] for x in row["items"][2:]],
                         ["settingMoodEnergy:fun","settingDiversity:discover","settingLanguage:ru","activity:run"])

    def test_custom_session_and_expiry(self):
        self.c.rotor_session_new.side_effect=[
            N(sequence=[N(track=song(i))],batch_id="b",radio_session_id="sid") for i in [3,4]]
        self.c.rotor_session_tracks.return_value=N(unknown_session=True)
        target={"CustomWave":["settingDiversity:discover","settingLanguage:ru"]}
        row = b.browse(self.c,target,None)["shelves"][0]
        more = b.browse(self.c,target,row["continuation"])["shelves"][0]
        self.assertEqual(self.ids(more),["4"])
        for call in self.c.rotor_session_new.call_args_list:
            self.assertEqual(call.args[0],["user:onyourwave"]+target["CustomWave"])

    def test_chart_shortcuts(self):
        self.c.chart.return_value=N(chart=N(tracks=[N(track=song(9))]))
        row = b.browse(self.c,"Home",None)["shelves"][0]
        self.assertEqual(self.ids(row),["9"])
        self.assertEqual([x["Collection"]["target"] for x in row["items"][:3]],["Explore","World","WaveSettings"])
        b.browse(self.c,"World",None)
        self.c.chart.assert_called_with("world")

    def test_my_library(self):
        self.c.users_playlists_list.return_value=[N(title="Мой",kind=9,track_count=1,cover=None)]
        self.c.users_likes_playlists.return_value=[N(playlist=N(owner=N(uid=47),title="Рок",kind=6,track_count=4,cover=None))]
        row=b.browse(self.c,"Library",None)["shelves"][0]
        self.assertEqual([x["Collection"]["target"] for x in row["items"]],["Likes",{"DataPlaylist":"9"},{"Playlist":"47:6"}])

    def test_favorites_first_across_pages(self):
        self.c.search.side_effect = [N(tracks=N(per_page=2,total=4,results=[song(i) for i in batch])) for batch in [(3,8),(7,5)]]
        target={"LibrarySearch":"аВТор песня"}
        row=b.browse(self.c,target,None)["shelves"][0]
        self.assertEqual(self.ids(row),["7","8","3"])
        more=b.browse(self.c,target,row["continuation"])["shelves"][0]
        self.assertEqual(self.ids(more),["5"])
        self.assertEqual(self.c.tracks.call_count,1)

    def test_liked_artist_and_collaboration(self):
        other = song(8)
        other.artists[0].id = 32
        self.c.tracks.side_effect = lambda ids:[song(7),other]
        row=b.browse(self.c,{"Browse":{"id":"1","params":"liked:Автор"}},None)["shelves"][0]
        self.assertEqual(self.ids(row),["7"])
        duet = song(9)
        duet.artists.extend(other.artists)
        self.c.tracks.side_effect = lambda ids:[duet]
        row=b.browse(self.c,{"ArtistForTrack":"9"},None)["shelves"][0]
        self.assertEqual([x["Collection"]["target"]["Browse"]["id"] for x in row["items"]],["1","32"])

    def test_artist_from_track_and_popularity(self):
        row=b.browse(self.c,{"ArtistForTrack":"42"},None)["shelves"][0]
        self.assertEqual(self.ids(row),["1","2","3"])
        self.c.artists_brief_info.return_value=N(popular_tracks=[song(3),song(2)])
        top=b.browse(self.c,row["items"][0]["Collection"]["target"],None)["shelves"][0]
        self.assertEqual(self.ids(top),["3","2","1"])
        self.assertEqual(row["items"][1]["Collection"]["target"]["Browse"]["params"],"liked:Автор")
        self.assertEqual(row["items"][2]["Collection"]["target"]["Browse"]["params"],"heard:Автор")

    def test_cloud_and_local_wave_only(self):
        from yandex_music import MusicHistory
        def group(seed,ids):
            return dict(context=dict(type="wave",data=dict(itemId=dict(seeds=[seed]))),
                        tracks=[dict(type="track",data=dict(itemId=dict(trackId=i))) for i in ids])
        self.c.music_history.return_value=MusicHistory.de_json(dict(historyTabs=[dict(items=[
            group("user:onyourwave",["12","13"]),group("track:45",["57"])])]),None)
        self.assertTrue(b.write_data(b.profile(12,"wave"),["10","12"]))
        row=b.browse(self.c,{"Browse":{"id":"1","params":"heard:Автор"}},None)["shelves"][0]
        self.assertEqual(self.ids(row),["10","12","13"])
        self.c.music_history.side_effect=TimeoutError
        self.assertEqual(b.heard(self.c),["10","12"])
        self.c.me.account.uid=13
        with self.assertRaises(b.Problem):
            b.heard(self.c)

    def test_me_protocol(self):
        with patch("yandex_music.Client",return_value=self.c):
            self.c.me.account.display_name = "Тест"
            self.assertEqual(b.run({"op":"me","token":"fake"}),["Тест","12"])

if __name__=="__main__":
    unittest.main()
