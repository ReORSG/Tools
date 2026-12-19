'use strict';
const SCENE_RESERVED=/^(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i;
const SCENE_NAME_MAX_LENGTH=120;
const SCENE_NAME_FORMAT=`半角英小文字で始まる英小文字・数字・_（1～${SCENE_NAME_MAX_LENGTH}文字、scene_indexは予約名）`;
function validSceneFilename(name){
 return typeof name==='string'&&name.length<=SCENE_NAME_MAX_LENGTH&&
  !SCENE_RESERVED.test(name)&&SceneStudio.validSceneName(name);
}
function sceneFilePath(name){return `out/scene/${name}.json`}
function renderScene(){SceneStudio.render()}
