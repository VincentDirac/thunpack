#!/usr/bin/env python3
"""
BGM metadata processing utilities.
"""

from argparse import ArgumentParser
import os


def getMusicCMT(filePath: str) -> dict:
    with open(filePath, "r+", encoding="utf-8") as f:
        bgmObj = {}
        bgmFileName = ""
        for line in f:
            if "@bgm/" in line:
                # 查找BGM文件名
                bgmFileName = (
                    line.lstrip("@bgm/").rstrip("\n").rstrip(".wav").upper() + ".WAV"
                )
            elif "♪" in line:
                # 查找BGM名
                bgmName = line.lstrip("♪").rstrip("\n")
                bgmObj[bgmFileName] = bgmName
    return bgmObj


def getBFAJson(bgmObj: dict, filePath: str) -> dict:
    with open(filePath, "r+", encoding="utf-8") as f:
        info = {}
        bgmList = []
        # 处理ZUN的特殊癖好
        spList = {"TH128_08.WAV": "プレイヤーズスコア"}
        for line in f:
            line = line.rstrip("\n")
            if line == "":
                continue
            if line != "[THBGM]":
                lines = line.split(" = ")
                key = lines[0]
                value = lines[1]
                if key == "BGM":
                    # 如果是BGM列，将其转为数组
                    bgmLine = value.split(", ")
                    # BGM文件名字
                    fileName = bgmLine[0]
                    bgmName = bgmObj.get(fileName)
                    if bgmName is None:
                        # 处理复用文件名
                        if spList.get(fileName) is not None:
                            bgmName = spList.get(fileName)
                        else:
                            bgmName = fileName
                    # 地址
                    hexs = [bgmLine[1], bgmLine[2], bgmLine[3], bgmLine[4]]
                    # 存储一个BGM对象
                    bgm = {"Name": bgmName, "FileName": fileName, "Address": hexs}
                    # 走你
                    bgmList.append(bgm)
                else:
                    # 普通键值正常写入
                    info[key] = value
        info["BGM"] = bgmList
    return info


# 输出新的BFA信息
def outputBFA(bfaInfo: dict, filePath: str) -> None:
    with open(filePath, "w+", encoding="utf-8") as f:
        f.write("[THBGM]\n")
        for line in bfaInfo:
            key = line
            value = bfaInfo[key]
            if key == "BGM":
                # 如果是BGM键，转回重复键模式
                newLine = "\n"
                for bgm in value:
                    bgmName = bgm["Name"]
                    address = ", ".join(bgm["Address"])
                    newLine += key + " = " + ", ".join([bgmName, address]) + "\n"
            else:
                newLine = key + " = " + value + "\n"
            f.write(newLine)


# 输出曲目列表（排序后）
def outputBGMListWithSort(bgmList: list, filePath: str) -> None:
    with open(filePath, "w+", encoding="utf-8") as f:
        # 按文件序号排序BGM
        bgmList = sorted(bgmList, key=lambda k: k["FileName"])
        for bgm in bgmList:
            bgmLine = (", ").join([bgm["FileName"], bgm["Name"]]) + "\n"
            f.write(bgmLine)


def process_bgm_metadata(cmt_path: str, bfa_dir: str) -> None:
    """Process BGM metadata from musiccmt and BgmForAll.ini to generate enhanced files."""
    bgmInfo = getMusicCMT(cmt_path)
    bfaInfo = getBFAJson(bgmInfo, os.path.join(bfa_dir, "BgmForAll.ini"))
    outputBFA(bfaInfo, os.path.join(bfa_dir, "BgmForAll+.ini"))
    outputBGMListWithSort(bfaInfo["BGM"], os.path.join(bfa_dir, "BgmList.txt"))


def main():
    """Main function for command-line usage."""
    arg_parser = ArgumentParser()
    arg_parser.add_argument("-c", "--cmt", help="musiccmt文件名(路径)", metavar="File")
    arg_parser.add_argument("-d", "--dir", help="BFA配置所在目录", metavar="File")
    args = arg_parser.parse_args()
    cmtName = args.cmt if args.cmt else "./data/musiccmt.txt"
    bfaDir = args.dir if args.dir else "./bgm/"

    process_bgm_metadata(cmtName, bfaDir)


if __name__ == '__main__':
    main()
