#pragma once
#include <sqlite3.h>
#include <array>
#include <string>
#include <cstdlib>
#include <memory>
using Upcoming = std::array<std::string,3>;
inline Upcoming readUpcoming(const std::string& title) {
    Upcoming result{};
    auto home=std::getenv("HOME");
    if (!home || title.empty()) return result;
    auto path=std::string(home)+"/.var/app/io.github.nolight132.sonora/data/sonora/state.sqlite";
    sqlite3* db=nullptr;
    int rc=sqlite3_open_v2(path.c_str(),&db,SQLITE_OPEN_READONLY,nullptr);
    std::unique_ptr<sqlite3,decltype(&sqlite3_close)> guard(db,sqlite3_close);
    if(rc!=SQLITE_OK) return result;
    sqlite3_stmt* stmt=nullptr;
    const char* sql=R"(SELECT json_extract(q.value,'$.name'),json_extract(q.value,'$.artists')
      FROM app_state a,json_each(a.value,'$.resume.upcoming') q
      WHERE a.key='runtime' AND json_extract(a.value,'$.resume.current.name')=?1
      AND q.key BETWEEN 0 AND 2 ORDER BY q.key LIMIT 3)";
    if(sqlite3_prepare_v2(db,sql,-1,&stmt,nullptr)!=SQLITE_OK) return result;
    std::unique_ptr<sqlite3_stmt,decltype(&sqlite3_finalize)> query(stmt,sqlite3_finalize);
    sqlite3_bind_text(stmt,1,title.c_str(),-1,SQLITE_TRANSIENT);
    for(auto& row:result){
        if(sqlite3_step(stmt)!=SQLITE_ROW) break;
        auto name=sqlite3_column_text(stmt,0), artist=sqlite3_column_text(stmt,1);
        if(name) row=reinterpret_cast<const char*>(name);
        if(artist && *artist) {row+="  /  "; row+=reinterpret_cast<const char*>(artist);}
    }
    return result;
}
