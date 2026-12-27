import {build} from 'esbuild'
import {mkdir,copyFile} from 'node:fs/promises'
import {join} from 'node:path'
const outdir=process.argv[2]
await mkdir(outdir,{recursive:true})
await build({entryPoints:['android/reader.js'],bundle:true,minify:true,outdir,format:'esm',splitting:true,target:'chrome96',
  assetNames:'[name]-[hash]',loader:{'.woff2':'file','.woff':'file','.ttf':'file'},legalComments:'inline'})
await copyFile('android/index.html',join(outdir,'index.html'))
const consoleDir=join(outdir,'..','console')
await build({entryPoints:['android/console.js'],bundle:true,minify:true,outdir:consoleDir,format:'esm',target:'chrome96',legalComments:'inline'})
await copyFile('android/console.html',join(consoleDir,'index.html'))
