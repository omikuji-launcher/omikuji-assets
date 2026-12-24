use std::collections::BTreeMap;

use prost::Message;

#[derive(PartialEq, Message)]
pub struct BuildManifest {
    #[prost(message, repeated, tag = "1")]
    pub files: Vec<BuildFile>,
}

#[derive(PartialEq, Message)]
pub struct BuildFile {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(message, repeated, tag = "2")]
    pub chunks: Vec<BuildChunk>,
    #[prost(int32, tag = "3")]
    pub kind: i32,
    #[prost(uint64, tag = "4")]
    pub size: u64,
    #[prost(string, tag = "5")]
    pub md5: String,
}

#[derive(PartialEq, Message)]
pub struct BuildChunk {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(uint64, tag = "3")]
    pub offset: u64,
    #[prost(uint64, tag = "5")]
    pub unpacked_size: u64,
}

#[derive(PartialEq, Message)]
pub struct PatchManifest {
    #[prost(message, repeated, tag = "1")]
    pub files: Vec<PatchFile>,
    #[prost(btree_map = "string, message", tag = "2")]
    pub unused: BTreeMap<String, UnusedFiles>,
}

#[derive(PartialEq, Message)]
pub struct PatchFile {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(uint64, tag = "2")]
    pub size: u64,
    #[prost(string, tag = "3")]
    pub md5: String,
    #[prost(btree_map = "string, message", tag = "4")]
    pub patches: BTreeMap<String, Patch>,
}

#[derive(PartialEq, Message)]
pub struct Patch {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(uint64, tag = "6")]
    pub offset: u64,
    #[prost(uint64, tag = "7")]
    pub size: u64,
    #[prost(string, tag = "8")]
    pub original_name: String,
    #[prost(uint64, tag = "9")]
    pub original_size: u64,
    #[prost(string, tag = "10")]
    pub original_md5: String,
}

#[derive(PartialEq, Message)]
pub struct UnusedFiles {
    #[prost(message, repeated, tag = "1")]
    pub files: Vec<UnusedFile>,
}

#[derive(PartialEq, Message)]
pub struct UnusedFile {
    #[prost(string, tag = "1")]
    pub name: String,
}
